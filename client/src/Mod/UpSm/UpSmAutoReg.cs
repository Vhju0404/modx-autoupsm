using System;
using System.IO;
using System.Threading;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Quản lý vòng đời Auto-Reg Guest User (-101): nhận User mới từ server, cập nhật ModConfig/Bridge/SessionGuard,
    /// ghi backup an toàn đa tiến trình bằng named Mutex và retry gửi user_registered mỗi 3s tới khi Go ACK.
    /// </summary>
    public sealed class UpSmAutoReg
    {
        private const string BackupMutexName = @"Local\ModX_NRO_RegBackup_Lock";
        private readonly object sync = new object();
        private string pendingAckUser;
        private long lastEmitMs;

        public void OnReceived(string realUser, UpSmBridge bridge)
        {
            if (string.IsNullOrWhiteSpace(realUser)) return;
            string clean = realUser.Trim();
            long nowMs = Environment.TickCount64;

            ModConfig.Username = clean;
            ModConfig.Password = "";
            ModConfig.SetExtra("autoRegUser", "0");
            ModConfig.SetExtra("isGuestUser", "1");
            bridge?.UpdateUsername(clean);
            SessionGuard.Instance.OnAutoRegReceived(nowMs);

            lock (sync)
            {
                pendingAckUser = clean;
                lastEmitMs = nowMs;
            }
            bridge?.SendEvent("user_registered", clean);

            string svId = ModConfig.GetExtra("serverId", "");
            if (string.IsNullOrWhiteSpace(svId)) svId = ModConfig.GetServer().Id;
            ThreadPool.QueueUserWorkItem(_ => AppendBackupSafe(clean, svId));
        }

        public void OnAck(string ackUser)
        {
            lock (sync)
            {
                if (string.IsNullOrEmpty(pendingAckUser)) return;
                if (string.IsNullOrWhiteSpace(ackUser)
                    || string.Equals(pendingAckUser, ackUser.Trim(), StringComparison.OrdinalIgnoreCase))
                {
                    pendingAckUser = null;
                }
            }
        }

        public void TickAckRetry(long nowMs, UpSmBridge bridge)
        {
            string toEmit = null;
            lock (sync)
            {
                if (string.IsNullOrEmpty(pendingAckUser)) return;
                if (nowMs - lastEmitMs < 3000L) return;
                lastEmitMs = nowMs;
                toEmit = pendingAckUser;
            }
            bridge?.SendEvent("user_registered", toEmit);
        }

        private static void AppendBackupSafe(string realUser, string serverId)
        {
            Mutex mtx = null;
            bool acquired = false;
            try
            {
                mtx = new Mutex(false, BackupMutexName);
                try { acquired = mtx.WaitOne(500); }
                catch (AbandonedMutexException) { acquired = true; }
                string dir = Path.Combine(AppContext.BaseDirectory, "reg_backup");
                Directory.CreateDirectory(dir);
                File.AppendAllText(Path.Combine(dir, "registered_users.txt"), $"{realUser}||{serverId}{Environment.NewLine}");
            }
            catch { }
            finally
            {
                if (acquired) { try { mtx?.ReleaseMutex(); } catch { } }
                try { mtx?.Dispose(); } catch { }
            }
        }
    }
}
