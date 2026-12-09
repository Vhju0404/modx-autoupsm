using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Phần giao chiến Boss nhiệm vụ (Thần Mèo Karin / Tàu Pảy Pảy), mẹo tháo/mặc Áo trên Tháp Karin
    /// và nhặt vật phẩm nhiệm vụ dưới đất (73/75/78/85/14..20).
    /// </summary>
    public sealed partial class UpSmQuest
    {
        private bool needReequipArmorAtKarin;
        private bool payPayUnequipLogged;
        private bool payPayReequipLogged;
        private int payPayRemovedArmorId = -1;
        private long payPayArmorStartMs;
        private long payPayLastActMs;
        private long payPaySeenAtMs;
        private readonly Dictionary<int, long> unpickableUntil = new Dictionary<int, long>();
        private int lastPickItemId = -1;
        private int lastPickTries;

        private bool TryAttackQuestBoss(Char me, long nowMs, Action<string, string> setStatus)
        {
            if (TileMap.mapID == 47 && (GetCurrentTaskId(me) < 10
                || UpSmQuestCatalog.IsPayPayEncounterStep(me.taskMaint, ModConfig.Fold(UpSmQuestCatalog.GetCurrentSubNameLower(me)))))
            {
                WasFightingQuestBoss = false;
                return false;
            }
            Char boss = FindHostileQuestBoss(me);
            if (boss == null) { WasFightingQuestBoss = false; return false; }

            WasFightingQuestBoss = true;
            if (me.isCharge) me.stopUseChargeSkill();
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu) GameOps.CloseMenu();
            if ((GameOps.HpPercent <= 50 || GameOps.MpPercent <= 30) && GameOps.CanUseBeanNow())
                GameOps.UseBean();

            Skill best = PickBestAttackSkill(me);
            me.charFocus = boss;
            me.mobFocus = null;
            me.cdir = boss.cx >= me.cx ? 1 : -1;

            if (System.Math.Abs(me.cx - boss.cx) > 52 || System.Math.Abs(me.cy - boss.cy) > 52)
            {
                GameOps.TeleportTo(boss.cx + (me.cx < boss.cx ? -22 : 22), boss.cy, snapFloor: false, maxHopPx: 84);
                if (boss.cy < GameOps.FindFloorY(me.cx, boss.cy) - 12) me.cvy = 0;
                if (System.Math.Abs(me.cx - boss.cx) > 52 || System.Math.Abs(me.cy - boss.cy) > 52)
                {
                    setStatus?.Invoke("QUEST", $"Áp sát Boss: {boss.cName}");
                    return true;
                }
            }
            if (boss.cy < GameOps.FindFloorY(me.cx, boss.cy) - 12) me.cvy = 0;
            if (best != null && GameOps.CanFireGlobalAttack(nowMs) && ActionGate.TryPass(ActionChannel.Combat, nowMs))
            {
                lastActionMs = nowMs;
                GameOps.SelectSkillDirect(best, nowMs);
                var vc = new MyVector();
                vc.addElement(boss);
                Service.gI().sendPlayerAttack(new MyVector(), vc, 2);
                best.lastTimeUseThisSkill = mSystem.currentTimeMillis();
                GameOps.MarkGlobalAttackSent(nowMs);
            }
            setStatus?.Invoke("QUEST", $"Giao chiến Boss: {boss.cName} ({boss.cHP} HP)");
            return true;
        }

        public static bool ShouldReequipPayPayArmorNow(int mapId, bool hasTauPayPay, long elapsedSinceMapEnterMs)
        {
            if (mapId == 46) return false;
            if (mapId == 47) return hasTauPayPay || elapsedSinceMapEnterMs >= 6500L;
            return true;
        }

        private bool TryUnequipArmorAtKarin(Char me, long nowMs, Action<string, string> setStatus, Action<string> logEvent)
        {
            Item[] body = me.arrItemBody;
            int idx = (body != null && body.Length > 0 && body[0]?.template?.type == 0) ? 0 : -1;
            if (idx < 0) { HoldArmorOffForPayPay = true; needReequipArmorAtKarin = true; payPayReequipLogged = false; return false; }
            HoldArmorOffForPayPay = true;
            needReequipArmorAtKarin = true;
            payPayReequipLogged = false;
            payPayRemovedArmorId = body[0].template.id;
            if (GameOps.FreeBagSlots() < 1) return false;
            if (payPayArmorStartMs == 0) payPayArmorStartMs = nowMs;
            if (nowMs - payPayArmorStartMs >= 1400L) return false;
            if (nowMs - payPayLastActMs >= 400L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                payPayLastActMs = nowMs;
                if (!payPayUnequipLogged)
                {
                    payPayUnequipLogged = true;
                    logEvent?.Invoke("Tháo Áo trên Tháp Karin trước khi xuống đánh Tàu Pảy Pảy");
                }
                Service.gI().getItem(5, (sbyte)idx);
            }
            setStatus?.Invoke("QUEST", "Tháo Áo trên Tháp Karin...");
            return true;
        }

        private bool HandlePayPayArmorReequip(Char me, long nowMs, long mapEnteredAtMs, Action<string, string> setStatus, Action<string> logEvent)
        {
            if (TileMap.mapID != 46) { payPayArmorStartMs = 0; payPayUnequipLogged = false; }
            if (TileMap.mapID != 46 && TileMap.mapID != 47) HoldArmorOffForPayPay = false;
            if (!needReequipArmorAtKarin || TileMap.mapID == 46 || Char.ischangingMap || Char.isLockKey) return false;
            if (me.arrItemBody != null && me.arrItemBody.Length > 0 && me.arrItemBody[0]?.template?.type == 0)
            {
                needReequipArmorAtKarin = false;
                payPayReequipLogged = false;
                HoldArmorOffForPayPay = false;
                payPayRemovedArmorId = -1;
                return false;
            }
            long elapsed = mapEnteredAtMs > 0 ? nowMs - mapEnteredAtMs : 7000L;
            if (!ShouldReequipPayPayArmorNow(TileMap.mapID, FindTauPayPay(me) != null, elapsed))
            {
                return false;
            }
            Item found = null;
            if (me.arrItemBag != null)
            {
                for (int i = 0; i < me.arrItemBag.Length; i++)
                {
                    Item it = me.arrItemBag[i];
                    if (it?.template == null || it.template.type != 0) continue;
                    if (it.template.gender != 3 && it.template.gender != me.cgender) continue;
                    if (UpSmPotentialAndGear.GetEffectiveStrRequire(it) > me.cPower) continue;
                    if (payPayRemovedArmorId < 0 || it.template.id == payPayRemovedArmorId)
                    { found = it; break; }
                }
            }
            if (found == null) { needReequipArmorAtKarin = false; payPayReequipLogged = false; HoldArmorOffForPayPay = false; return false; }
            if (nowMs - payPayLastActMs >= 850L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                payPayLastActMs = nowMs;
                if (!payPayReequipLogged)
                {
                    payPayReequipLogged = true;
                    logEvent?.Invoke($"Mặc lại {found.template.name} chiến Tàu Pảy Pảy (0 mất máu)");
                }
                Service.gI().getItem(4, (sbyte)found.indexUI);
            }
            // Non-blocking: mặc áo song song, không làm chậm nhịp đánh Tàu 77
            return false;
        }

        private void TrackPickAttempt(int itemMapId, long nowMs)
        {
            if (itemMapId != lastPickItemId) { lastPickItemId = itemMapId; lastPickTries = 1; return; }
            if (++lastPickTries >= 6) { unpickableUntil[itemMapId] = nowMs + 20000L; lastPickItemId = -1; lastPickTries = 0; }
        }

        private ItemMap FindQuestGroundItem(Char me, string subFold, int curTaskId, sbyte taskNpcId, long nowMs)
        {
            if (GameScr.vItemMap == null) return null;
            bool wantMeat = subFold.Contains("duiga") || subFold.Contains("duiheo");
            bool wantBaby = taskNpcId < 0 && (subFold.Contains("duabe") || subFold.Contains("saobang") || curTaskId == 3);
            bool wantBook = subFold.Contains("truyen") || subFold.Contains("doremon");
            bool wantBall = subFold.Contains("ngocrong") || subFold.Contains("7sao");
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap im = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (im?.template == null) continue;
                if (unpickableUntil.TryGetValue(im.itemMapID, out long until) && nowMs < until) continue;
                if (im.playerId != -1 && im.playerId != 0 && im.playerId != me.charID && im.playerId != -me.charID) continue;
                int id = im.template.id;
                string itemFold = ModConfig.Fold(im.template.name ?? "");
                if (im.template.type == 21) return im; // Mọi vật phẩm nhiệm vụ chuẩn TeaMobi
                if ((id == 73 || id == 75) && wantMeat) return im;
                if (wantBaby && (id == 78 || itemFold.Contains("duabe"))) return im;
                if (wantBook && (id == 85 || itemFold.Contains("truyen") || itemFold.Contains("doremon"))) return im;
                if (id >= 14 && id <= 20 && (wantBall || (id == 20 && GameOps.FreeBagSlots() > 0))) return im;
            }
            return null;
        }

        private static Char FindTauPayPay(Char me)
        {
            if (GameScr.vCharInMap == null) return null;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char ch = GameScr.vCharInMap.elementAt(i) as Char;
                if (ch == null || ch == me || ch.charID >= 0 || ch.cHP <= 0) continue;
                string f = ModConfig.Fold(ch.cName ?? "");
                if (f.Contains("pay") || f.Contains("tau") || f.Contains("77")) return ch;
            }
            return null;
        }

        private static Char FindHostileQuestBoss(Char me)
        {
            if (GameScr.vCharInMap == null) return null;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char ch = GameScr.vCharInMap.elementAt(i) as Char;
                if (ch == null || ch == me || ch.cHP <= 0 || ch.statusMe == 14 || ch.statusMe == 15 || ch.isInvisiblez) continue;
                if (!UpSmQuestCatalog.IsCurrentQuestTargetBoss(ch, me)) continue;
                if (ch.cTypePk == 5 || ch.cTypePk == 3 || me.cTypePk == 5 || me.cTypePk == 3 || me.isMeCanAttackOtherPlayer(ch))
                    return ch;
            }
            return null;
        }

        private static Skill PickBestAttackSkill(Char me)
        {
            if (me?.vSkill == null) return me?.myskill;
            Skill best = null;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                Skill s = me.vSkill.elementAt(i) as Skill;
                if (s?.template == null || s.template.type == 2 || s.template.type == 3 || s.template.type == 4) continue;
                if (!GameOps.IsSkillReady(s)) continue;
                if (best == null || s.damage > best.damage) best = s;
            }
            return best;
        }

        private void RunMakeFriend(Char me, string subFold, long nowMs, Action<string, string> setStatus, Action requestSwitchZone)
        {
            int targetG = subFold.Contains("traidat") ? 0 : (subFold.Contains("namec") ? 1 : (subFold.Contains("xayda") ? 2 : -1));
            int hubMap = targetG >= 0 ? targetG * 7 : me.cgender * 7;
            if (TileMap.mapID != hubMap) { NavigateTo(hubMap, setStatus, "Đi tìm người kết bạn"); return; }

            if (GameScr.vCharInMap != null)
            {
                for (int i = 0; i < GameScr.vCharInMap.size(); i++)
                {
                    Char ch = GameScr.vCharInMap.elementAt(i) as Char;
                    if (ch == null || ch == me || ch.charID <= 0 || ch.cHP <= 0) continue;
                    if (targetG >= 0 && ch.cgender != targetG) continue;
                    if (friendTriedUntil.TryGetValue(ch.charID, out long until) && nowMs < until) continue;
                    if (nowMs - lastActionMs >= 2000L && ActionGate.TryPass(ActionChannel.Npc, nowMs))
                    {
                        lastActionMs = nowMs;
                        friendTriedUntil[ch.charID] = nowMs + 15000L;
                        Service.gI().friend(1, ch.charID);
                    }
                    setStatus?.Invoke("QUEST", $"Kết bạn với {ch.cName}");
                    return;
                }
            }
            if (nowMs - lastFriendSwitchMs >= 11000L) { lastFriendSwitchMs = nowMs; requestSwitchZone?.Invoke(); }
            setStatus?.Invoke("QUEST", "Tìm người chơi để kết bạn...");
        }

        private void RunAutoJoinClan(string query, long nowMs, Action<string, string> setStatus)
        {
            if (nowMs - lastClanJoinMs < 4500L) return;
            lastClanJoinMs = nowMs;
            clanJoinAttempts++;
            Clan[] clans = GameCanvas.panel?.clans;
            if (clans != null && clans.Length > 0)
            {
                string qf = ModConfig.Fold(query);
                for (int i = 0; i < clans.Length; i++)
                {
                    Clan cl = clans[i];
                    if (cl == null || cl.currMember >= cl.maxMember) continue;
                    if (qf.Length == 0 || ModConfig.Fold(cl.name ?? "").Contains(qf, StringComparison.Ordinal))
                    { Service.gI().clanMessage(2, null, cl.ID); setStatus?.Invoke("QUEST", $"Xin vào Bang {cl.name}"); return; }
                }
            }
            Service.gI().searchClan(query);
            setStatus?.Invoke("QUEST", $"Tìm Bang: {query}");
        }
    }
}
