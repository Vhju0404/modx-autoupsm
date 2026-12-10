using System.Collections.Generic;
using System.Text.Json;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    public sealed partial class UpSmPlugin
    {
        private static bool ReadBoolField(string json, string key, bool def)
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v)) return v.ValueKind == JsonValueKind.True || (v.ValueKind == JsonValueKind.False ? false : def); }
            catch { }
            return def;
        }

        private static int ReadIntField(string json, string key, int def)
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Number && v.TryGetInt32(out int n)) return n; }
            catch { }
            return def;
        }

        private static long ReadLongField(string json, string key, long def)
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Number && v.TryGetInt64(out long n)) return n; }
            catch { }
            return def;
        }

        private static List<string> ReadStringArrayField(string json, string key)
        {
            var list = new List<string>();
            if (string.IsNullOrWhiteSpace(json)) return list;
            try
            {
                using JsonDocument d = JsonDocument.Parse(json);
                if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Array)
                {
                    foreach (JsonElement it in v.EnumerateArray())
                        if (it.ValueKind == JsonValueKind.String) list.Add(it.GetString() ?? "");
                }
            }
            catch { }
            return list;
        }

        private static Dictionary<int, long> ReadIntLongMapField(string json, string key)
        {
            var map = new Dictionary<int, long>();
            if (string.IsNullOrWhiteSpace(json)) return map;
            try
            {
                using JsonDocument d = JsonDocument.Parse(json);
                if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Object)
                    foreach (JsonProperty p in v.EnumerateObject())
                        if (int.TryParse(p.Name, out int k) && p.Value.ValueKind == JsonValueKind.Number && p.Value.TryGetInt64(out long val))
                            map[k] = val;
            }
            catch { }
            return map;
        }

        private void ResolveEffectiveZoneConfig(Char me, out string effZoneMode, out int effZoneId, out bool isGroupFarm)
        {
            bool hasClan = me?.clan != null;
            (effZoneMode, effZoneId, isGroupFarm) = UpSmCombatHelper.ResolveEffectiveZoneConfigPure(
                profile.GroupFarmEnabled, profile.GroupByClan, hasClan,
                groupDrop.GroupEnabled, groupDrop.GroupMapId, groupDrop.GroupZoneId,
                profile.FarmMapID, profile.FarmZoneID, TileMap.mapID,
                overrideZoneMode, overrideZoneId);
        }

        private void HandleLockedMapFeedback(long nowMs)
        {
            int curTask = UpSmQuest.GetCurrentTaskId(GameOps.Me);
            int unlockTask = curTask + 1;
            int goal = MapRouter.Instance.TargetMapId;
            int stepTo = MapRouter.Instance.CurrentStepToMapId;
            if (goal >= 42 && goal <= 44) charm.AbortOnLockedMap(nowMs);
            if (stepTo >= 0 && stepTo != goal)
            {
                MapRouter.Instance.Graph.PenalizeEdge(TileMap.mapID, stepTo, nowMs, 60000);
                survival.MarkMapLocked(stepTo, System.Math.Max(unlockTask, UpSmDailyDb.MinTaskForMap(stepTo)));
                if (goal >= 0 && !UpSmDailyDb.IsMapAccessibleForTask(goal, curTask))
                {
                    survival.MarkMapLocked(goal, System.Math.Max(unlockTask, UpSmDailyDb.MinTaskForMap(goal)));
                    MapRouter.Instance.Cancel();
                }
                else MapRouter.Instance.ReplanCurrentRoute();
            }
            else if (goal >= 0)
            {
                survival.MarkMapLocked(goal, System.Math.Max(unlockTask, UpSmDailyDb.MinTaskForMap(goal)));
                MapRouter.Instance.Cancel();
            }
        }

        private bool CanUseGrindMap(int mapId, int curTask)
            => mapId >= 0 && UpSmDailyDb.IsMapAccessibleForTask(mapId, curTask) && !survival.IsMapLocked(mapId, curTask);

        private int ResolveTargetGrindMap(Char me)
        {
            int curTask = UpSmQuest.GetCurrentTaskId(me);
            bool preClanSolo = profile.GroupFarmEnabled && profile.GroupByClan && me?.clan == null;
            if (!preClanSolo && groupDrop.GroupEnabled && groupDrop.GroupMapId >= 0)
            {
                if (CanUseGrindMap(groupDrop.GroupMapId, curTask)) return groupDrop.GroupMapId;
                int stepped = UpSmDailyDb.StepDownUnlockedGroupMap(groupDrop.GroupMapId, curTask, m => survival.IsMapLocked(m, curTask));
                if (stepped >= 0) return stepped;
            }
            if (profile.IsMap12kPipeline && curTask >= 17)
            {
                int postMap = profile.GetEffectivePostQuestMapId();
                if (CanUseGrindMap(postMap, curTask)) return postMap;
            }
            if (profile.FarmMapID >= 0)
            {
                if (CanUseGrindMap(profile.FarmMapID, curTask)) return profile.FarmMapID;
                if (profile.GroupFarmEnabled && !preClanSolo)
                {
                    int stepped = UpSmDailyDb.StepDownUnlockedGroupMap(profile.FarmMapID, curTask, m => survival.IsMapLocked(m, curTask));
                    if (stepped >= 0) return stepped;
                }
            }
            if (CanUseGrindMap(overrideMapId, curTask)) return overrideMapId;
            if (!profile.DynamicPowerMap)
            {
                int def = me.cgender == 1 ? profile.DefaultMapNM : (me.cgender == 2 ? profile.DefaultMapXD : profile.DefaultMapTD);
                if (CanUseGrindMap(def, curTask)) return def;
            }
            return UpSmSurvival.SelectDynamicPowerMap(me.cgender, me.cPower, curTask, survival.MapTierPenalty, m => survival.IsMapLocked(m, curTask));
        }

        private bool IsServiceSessionBusy()
            => quest.WasFightingQuestBoss || clanCreate.AutoCreateActive || daily.IsPvpActive
                || buffFlag.IsBuySessionActive || charm.IsBuySessionActive || skillLearn.IsBusy || shopGear.IsBusy || survival.IsRecoveringHome;

        private void CancelQuestTravelIfHoldActivated(bool prevHold, Char me)
        {
            if (prevHold || me == null || IsServiceSessionBusy()) return;
            if (groupDrop.ShouldHoldQuestForGroup(profile, UpSmQuest.GetCurrentTaskId(me), me.cPower, me.clan != null))
                MapRouter.Instance.Cancel();
        }

        private void SamplePowerRate(Char me, long nowMs)
        {
            if (me.cPower <= 0) return;
            if (sessionStartAtMs == 0 || sessionStartPower <= 0 || me.cPower < sessionStartPower)
            { sessionStartAtMs = nowMs; sessionStartPower = me.cPower; return; }
            long elapsed = nowMs - sessionStartAtMs;
            if (elapsed >= 10000L && me.cPower > sessionStartPower)
                cachedPowerPerMin = (me.cPower - sessionStartPower) * 60000L / elapsed;
        }

        private void MaybeSendTelemetry(long nowMs)
        {
            if (nowMs - lastTelemetryAtMs < 1500L) return;
            PushTelemetryNow(nowMs);
        }

        private void PushTelemetryNow(long nowMs)
        {
            lastTelemetryAtMs = nowMs;
            UpSmTelemetry.Push(bridge, profile, combat, nowMs, cachedPowerPerMin, milestoneSent, blackScreenActive, fsmState, statusText,
                knownSkhCounts, skhTrackerInit, init => skhTrackerInit = init, targetTaskOverride, targetPowerOverride, charm, groupDrop, skillLearn, 0);
        }

        private void SetState(string state, string text)
        {
            fsmState = state ?? "IDLE";
            statusText = text ?? "";
            ModHost.HudStatus = $"[{fsmState}] {statusText}";
        }

        internal static string FormatPreWorldSessionStatus(SessionPhase phase, long remainSec, string reason)
        {
            string r = string.IsNullOrWhiteSpace(reason) ? "" : $" ({reason})";
            return phase switch
            {
                SessionPhase.Cooldown => remainSec > 0 ? $"Chờ cooldown đăng nhập ({remainSec}s){r}" : $"Hết cooldown đăng nhập{r}",
                SessionPhase.Backoff => remainSec > 0 ? $"Thử kết nối lại sau {remainSec}s{r}" : $"Đang kết nối lại{r}",
                SessionPhase.Maintenance => remainSec > 0 ? $"Server bảo trì — thử lại sau {remainSec}s" : "Đang kiểm tra lại server...",
                SessionPhase.Authenticating => "Đang đăng nhập server...",
                SessionPhase.Fatal => string.IsNullOrWhiteSpace(reason) ? "Lỗi đăng nhập nghiêm trọng" : reason,
                SessionPhase.CreateChar => "Đang tạo nhân vật / khai báo 18+...",
                _ => "Đang kết nối server..."
            };
        }

        private static string ReadStringField(string json, string key, string def = "")
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.String) return v.GetString() ?? def; }
            catch { }
            return def;
        }
    }
}
