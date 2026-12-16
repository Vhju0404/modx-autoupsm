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
                int dstX = boss.cx + (me.cx < boss.cx ? -22 : 22);
                TilePathfinder.SanitizeOpenPoint(dstX, boss.cy, out int safeX, out int safeY);
                GameOps.MoveToward(safeX, safeY, GameScr.canAutoPlay ? 84 : 48, snapFloor: false, exact: true);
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
            if (mapId == 46 || mapId == 1) return false;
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
            bool atKarinPrep = TileMap.mapID == 46 || TileMap.mapID == 1;
            if (!atKarinPrep) { payPayArmorStartMs = 0; payPayUnequipLogged = false; }
            if (!atKarinPrep && TileMap.mapID != 47) HoldArmorOffForPayPay = false;
            if (!needReequipArmorAtKarin || atKarinPrep || Char.ischangingMap || Char.isLockKey) return false;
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

        private ItemMap FindQuestGroundItem(Char me, UpSmLootPick sharedLoot, string subFold, int curTaskId, sbyte taskNpcId, long nowMs)
        {
            if (GameScr.vItemMap == null) return null;
            bool wantMeat = UpSmI18n.ContainsAny(subFold, "duiga", "duiheo", "drumstick", "chickenthigh", "chicken", "thigh", "pahaayam", "paha", "daging");
            bool wantBaby = taskNpcId < 0 && (UpSmI18n.ContainsAny(subFold, "duabe", "saobang", "baby", "child", "shootingstar", "meteor", "bayi", "bocah", "anak", "bintangjatuh") || curTaskId == 3);
            bool wantBook = UpSmI18n.ContainsAny(subFold, "truyen", "doremon", "comic", "komik");
            bool wantBall = UpSmI18n.ContainsAny(subFold, "ngocrong", "7sao", "dragonball", "7star", "bolanaga", "7bintang");
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap im = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (im?.template == null || im.status == 2) continue;
                if (sharedLoot != null && sharedLoot.IsSkipped(UpSmLootPick.MakeKey(im), nowMs)) continue;
                if (im.playerId != -1 && im.playerId != 0 && im.playerId != me.charID && im.playerId != -me.charID) continue;
                int id = im.template.id;
                string itemFold = ModConfig.Fold(im.template.name ?? "");
                if (im.template.type == 21) return im; // Mọi vật phẩm nhiệm vụ chuẩn TeaMobi
                if ((id == 73 || id == 75) && wantMeat) return im;
                if (wantBaby && (id == 78 || UpSmI18n.ContainsAny(itemFold, "duabe", "child", "baby", "bocah", "bayi"))) return im;
                if (wantBook && (id == 85 || UpSmI18n.ContainsAny(itemFold, "truyen", "doremon", "comic", "komik"))) return im;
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
                if (UpSmI18n.ContainsAny(f, "pay", "tau", "77", "taopaipai", "mercenarytao")) return ch;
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
            int targetG = UpSmI18n.ContainsAny(subFold, "traidat", "earth", "bumi") ? 0
                : (UpSmI18n.ContainsAny(subFold, "namec", "namek") ? 1
                : (UpSmI18n.ContainsAny(subFold, "xayda", "saiya", "saiyan") ? 2 : -1));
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
