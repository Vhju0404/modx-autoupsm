using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Threading;
using ModKit;

namespace Mod.UpSm
{
    public readonly struct UpSmLootDto
    {
        public readonly int TemplateId;
        public readonly string Name;
        public readonly int Type;
        public readonly string Slot;
        public readonly bool IsSkh;
        public readonly string SetName;
        public readonly int Stars;
        public readonly string Location;
        public readonly string[] Options;

        public UpSmLootDto(int templateId, string name, int type, string slot, bool isSkh, string setName, int stars, string location, string[] options)
        {
            TemplateId = templateId;
            Name = name ?? "";
            Type = type;
            Slot = slot ?? "";
            IsSkh = isSkh;
            SetName = setName ?? "";
            Stars = stars;
            Location = location ?? "bag";
            Options = options;
        }
    }

    public readonly struct UpSmInboundCmd
    {
        public readonly string Cmd;
        public readonly string RawDataJson;
        public UpSmInboundCmd(string cmd, string rawDataJson) { Cmd = cmd; RawDataJson = rawDataJson; }
    }

    /// <summary>
    /// Cầu nối TCP NDJSON clean-room (127.0.0.1) khớp 1-1 với Go QLTK (internal/protocol/hub.go).
    /// Tách ranh giới luồng tuyệt đối: luồng nền chỉ I/O socket, Main Thread xả lệnh qua PumpInbound (<=16/tick).
    /// </summary>
    public sealed class UpSmBridge
    {
        private const string BrandTitle = "MOD X";
        private const string BrandTeam = "H TEAM";
        private const string BrandSessionKey = "HX9#2026!HTEAM@MODX";
        private const int MaxOutbound = 256;
        private const int MaxInbound = 256;
        private const int MaxLineChars = 262144;
        private const int MaxCommandsPerTick = 16;

        private readonly ConcurrentQueue<string> outbound = new ConcurrentQueue<string>();
        private readonly ConcurrentQueue<UpSmInboundCmd> inbound = new ConcurrentQueue<UpSmInboundCmd>();
        private volatile bool running;
        private volatile bool connected;
        private Thread worker;
        private int port;
        private string accountId = "";
        private volatile string username = "";
        private int captchaSeq;

        public bool IsConnected => connected;

        /// <summary>Chữ ký FNV-1a 64-bit khớp 1-1 với internal/store/layout_cache.go ComputeSessionSig.</summary>
        public static string ComputeSessionSig(string accId)
            => FnvHex64($"{BrandTitle}:{BrandTeam}:{BrandSessionKey}:C:{(accId ?? "").Trim()}");

        /// <summary>Mã xác thực ngược khớp 1-1 với internal/store/layout_cache.go ComputeServerAck.</summary>
        public static string ComputeServerAck(string accId)
            => FnvHex64($"{BrandTeam}:{BrandTitle}:{BrandSessionKey}:S:{(accId ?? "").Trim()}");

        private static string FnvHex64(string s)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(s);
            ulong h = 14695981039346656037UL;
            for (int i = 0; i < bytes.Length; i++)
            {
                h ^= bytes[i];
                h *= 1099511628211UL;
            }
            return h.ToString("x16");
        }

        public void Start(int ipcPort, string accId, string user)
        {
            if (running || ipcPort <= 0 || string.IsNullOrWhiteSpace(accId)) return;
            port = ipcPort;
            accountId = accId.Trim();
            username = user ?? "";
            running = true;
            worker = new Thread(WorkerLoop) { IsBackground = true, Name = "UpSmBridge" };
            worker.Start();
        }

        public void UpdateUsername(string newUser)
        {
            if (!string.IsNullOrWhiteSpace(newUser))
                username = newUser.Trim();
        }

        public void Stop()
        {
            running = false;
            connected = false;
            try { worker?.Join(400); } catch { }
            worker = null;
            while (outbound.TryDequeue(out _)) { }
            while (inbound.TryDequeue(out _)) { }
        }

        public void EnqueueRaw(string jsonLine)
        {
            if (!running || string.IsNullOrEmpty(jsonLine)) return;
            if (outbound.Count >= MaxOutbound) outbound.TryDequeue(out _);
            outbound.Enqueue(jsonLine);
        }

        public void SendEvent(string kind, string message, UpSmLootDto? item = null)
        {
            if (!running || string.IsNullOrEmpty(kind)) return;
            using var ms = new MemoryStream(256);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "event");
                w.WriteString("account_id", accountId);
                w.WriteString("username", username);
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteString("kind", kind);
                w.WriteString("message", message ?? "");
                if (item.HasValue)
                {
                    w.WritePropertyName("item");
                    WriteLootItem(w, item.Value);
                }
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        public string SendCaptcha(byte[] pngBytes, string hint)
        {
            if (!running || pngBytes == null || pngBytes.Length == 0 || pngBytes.Length > 131072) return "";
            string reqId = $"cap_{Environment.ProcessId}_{Interlocked.Increment(ref captchaSeq)}";
            using var ms = new MemoryStream(pngBytes.Length * 2 + 256);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "captcha");
                w.WriteString("account_id", accountId);
                w.WriteString("username", username);
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteString("request_id", reqId);
                w.WriteString("image_b64", Convert.ToBase64String(pngBytes));
                if (!string.IsNullOrEmpty(hint)) w.WriteString("hint", hint);
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
            return reqId;
        }

        public void SendTelemetry(Action<Utf8JsonWriter> writePayload)
        {
            if (!running || writePayload == null) return;
            using var ms = new MemoryStream(1024);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "telemetry");
                w.WriteString("account_id", accountId);
                w.WriteString("username", username);
                w.WritePropertyName("payload");
                w.WriteStartObject();
                writePayload(w);
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        public static void WriteLootItem(Utf8JsonWriter w, UpSmLootDto it)
        {
            w.WriteStartObject();
            w.WriteNumber("template_id", it.TemplateId);
            w.WriteString("name", it.Name);
            w.WriteNumber("type", it.Type);
            w.WriteString("slot", it.Slot);
            w.WriteBoolean("is_skh", it.IsSkh);
            w.WriteString("set_name", it.SetName);
            w.WriteNumber("stars", it.Stars);
            w.WriteString("location", it.Location);
            if (it.Options != null && it.Options.Length > 0)
            {
                w.WritePropertyName("options");
                w.WriteStartArray();
                for (int i = 0; i < it.Options.Length; i++)
                    w.WriteStringValue(it.Options[i]);
                w.WriteEndArray();
            }
            w.WriteEndObject();
        }

        public int PumpInbound(Action<UpSmInboundCmd> handler)
        {
            if (handler == null) return 0;
            int n = 0;
            while (n < MaxCommandsPerTick && inbound.TryDequeue(out UpSmInboundCmd cmd))
            {
                n++;
                try { handler(cmd); } catch { }
            }
            return n;
        }

        private string BuildHelloJson()
        {
            using var ms = new MemoryStream(256);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "hello");
                w.WriteString("account_id", accountId);
                w.WriteString("username", username);
                w.WriteNumber("pid", Environment.ProcessId);
                w.WriteString("sig", ComputeSessionSig(accountId));
                w.WriteEndObject();
            }
            return Encoding.UTF8.GetString(ms.ToArray());
        }

        private void WorkerLoop()
        {
            while (running)
            {
                TcpClient client = null;
                try
                {
                    client = new TcpClient { NoDelay = true };
                    client.Connect("127.0.0.1", port);
                    using NetworkStream stream = client.GetStream();
                    using var writer = new StreamWriter(stream, new UTF8Encoding(false), 4096, leaveOpen: true) { AutoFlush = true };
                    using var reader = new StreamReader(stream, Encoding.UTF8, false, 4096, leaveOpen: true);

                    writer.WriteLine(BuildHelloJson());
                    connected = true;

                    Thread readThread = new Thread(() =>
                    {
                        try
                        {
                            while (running)
                            {
                                string line = ReadBoundedLine(reader, MaxLineChars, out bool eof);
                                if (eof) break;
                                if (string.IsNullOrWhiteSpace(line)) continue;
                                if (TryParseServerCmd(line, out UpSmInboundCmd parsed))
                                {
                                    if (inbound.Count >= MaxInbound) inbound.TryDequeue(out _);
                                    inbound.Enqueue(parsed);
                                }
                            }
                        }
                        catch { }
                    }) { IsBackground = true, Name = "UpSmBridgeRead" };
                    readThread.Start();

                    while (running && client.Connected && readThread.IsAlive)
                    {
                        bool sent = false;
                        while (outbound.TryDequeue(out string msg))
                        {
                            writer.WriteLine(msg);
                            sent = true;
                        }
                        if (!sent) Thread.Sleep(35);
                    }
                }
                catch { }
                finally
                {
                    connected = false;
                    try { client?.Close(); } catch { }
                }
                if (running) Thread.Sleep(1000);
            }
        }

        internal static bool TryParseServerCmd(string line, out UpSmInboundCmd result)
        {
            result = default;
            try
            {
                using JsonDocument doc = JsonDocument.Parse(line);
                if (doc.RootElement.ValueKind != JsonValueKind.Object) return false;
                if (!doc.RootElement.TryGetProperty("cmd", out JsonElement cmdEl) || cmdEl.ValueKind != JsonValueKind.String)
                    return false;
                string cmd = cmdEl.GetString() ?? "";
                if (string.IsNullOrEmpty(cmd)) return false;
                string rawData = doc.RootElement.TryGetProperty("data", out JsonElement dataEl) ? dataEl.GetRawText() : "";
                result = new UpSmInboundCmd(cmd, rawData);
                return true;
            }
            catch { return false; }
        }

        private static string ReadBoundedLine(StreamReader reader, int maxChars, out bool eof)
        {
            eof = false;
            var sb = new StringBuilder(256);
            bool overflow = false;
            int ch;
            while ((ch = reader.Read()) != -1)
            {
                if (ch == '\n') return overflow ? null : sb.ToString();
                if (ch == '\r') continue;
                if (!overflow)
                {
                    if (sb.Length < maxChars) sb.Append((char)ch);
                    else overflow = true;
                }
            }
            eof = sb.Length == 0 && !overflow;
            return overflow || sb.Length == 0 ? null : sb.ToString();
        }
    }
}
