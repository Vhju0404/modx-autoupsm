using System;
using ModKit;

namespace Mod.Core
{
    /// <summary>
    /// Bộ API thao tác game clean-room đã xác minh thân hàm callee.
    /// Mọi lệnh gửi mạng đều đi qua ActionGate; di chuyển chia bước chống kéo ngược server.
    /// </summary>
    public static partial class GameOps
    {
        private static long lastResetPointAtMs;
        private static int resetPointCountOnMap;
        private static int recentResetPointCount;
        private static long suspendPhysicsUntilMs;
        private static long lastGlobalAttackAtMs;
        private static long lastSelectSkillAtMs;

        public const long MinGlobalAttackGapMs = 320L;
        public const long MinSkillSwitchAttackGapMs = 360L;

        public static void ResetAttackCadenceForTest()
        {
            lastGlobalAttackAtMs = 0;
            lastSelectSkillAtMs = 0;
        }

        public static long ComputeEffectiveSkillCooldownMs(int rawCoolDownMs, int skillType, int templateId, int staleHits = 0)
        {
            long cd = System.Math.Max(0L, rawCoolDownMs);
            if (skillType >= 2 || templateId == 7 || templateId == 18 || templateId == 20 || templateId == 22 || templateId == 23)
                return System.Math.Max(500L, cd + 500L);
            long pad = staleHits >= 2 ? 40L : 15L;
            return System.Math.Max(MinGlobalAttackGapMs, cd + pad);
        }

        public static bool CanFireGlobalAttack(long nowMs, long minGapMs = MinGlobalAttackGapMs)
            => lastGlobalAttackAtMs <= 0 || nowMs - lastGlobalAttackAtMs >= minGapMs;

        public static void MarkGlobalAttackSent(long nowMs)
            => lastGlobalAttackAtMs = nowMs;

        public static bool SelectSkillDirect(Skill skill, long nowMs, bool force = false)
        {
            Char me = Me;
            if (!InGame || me == null || skill?.template == null) return false;
            if (!force && me.myskill == skill) return true;
            if (!force && nowMs - lastSelectSkillAtMs < 180L) return false;
            lastSelectSkillAtMs = nowMs;
            me.myskill = skill;
            Service.gI().selectSkill(skill.template.id);
            return true;
        }

        public static int ResetPointCountOnMap => resetPointCountOnMap;
        public static void NotifyResetPoint()
        {
            long now = Environment.TickCount64;
            recentResetPointCount = (lastResetPointAtMs > 0 && now - lastResetPointAtMs <= 15_000L)
                ? recentResetPointCount + 1
                : 1;
            lastResetPointAtMs = now;
            resetPointCountOnMap++;
            suspendPhysicsUntilMs = 0;
        }
        public static void ResetMapMoveCounters()
        {
            resetPointCountOnMap = 0;
            recentResetPointCount = 0;
            lastResetPointAtMs = 0;
            suspendPhysicsUntilMs = 0;
        }
        public static bool IsResetPointSettling(long nowMs)
            => lastResetPointAtMs > 0 && nowMs - lastResetPointAtMs < 350L;
        public static bool IsFastMovePaused(long nowMs)
            => lastResetPointAtMs > 0 && recentResetPointCount >= 2 && nowMs - lastResetPointAtMs < 8_000L;
        public static void SuspendPhysicsFor(long durationMs, long nowMs = 0)
        {
            long t = nowMs > 0 ? nowMs : Environment.TickCount64;
            suspendPhysicsUntilMs = t + System.Math.Max(0L, durationMs);
        }
        public static bool IsPhysicsSuspended(long nowMs = 0)
        {
            long until = suspendPhysicsUntilMs;
            if (until <= 0) return false;
            long t = nowMs > 0 ? nowMs : Environment.TickCount64;
            return t < until;
        }
        public static (int nx, int ny, bool arrived) ComputeClampedHop(int curX, int curY, int dstX, int dstY, int maxHopPx, int maxW, int maxH)
        {
            int hop = System.Math.Clamp(maxHopPx, 24, 120);
            int dx = dstX - curX;
            int dy = dstY - curY;
            long distSq = (long)dx * dx + (long)dy * dy;
            long hopSq = (long)hop * hop;
            int stepX = dx;
            int stepY = dy;
            if (distSq > hopSq && distSq > 0)
            {
                double scale = hop / System.Math.Sqrt(distSq);
                stepX = (int)System.Math.Round(dx * scale);
                stepY = (int)System.Math.Round(dy * scale);
                if (stepX == 0 && dx != 0) stepX = dx > 0 ? 1 : -1;
                if (stepY == 0 && dy != 0) stepY = dy > 0 ? 1 : -1;
            }
            int nx = System.Math.Clamp(curX + stepX, 2, maxW);
            int ny = System.Math.Clamp(curY + stepY, 2, maxH);
            return (nx, ny, nx == dstX && ny == dstY);
        }

        public static Char Me => Char.myCharz();

        public static bool InGame
        {
            get
            {
                Char me = Char.myCharz();
                return GameCanvas.currentScreen == GameScr.instance
                    && me != null
                    && !string.IsNullOrEmpty(me.cName)
                    && !Char.isLoadingMap
                    && Session_ME.gI().isConnected();
            }
        }

        public static bool EvaluateIsDeadPure(bool isDie, long hp, int statusMe, int mapId, int homeMapId)
        {
            if (hp > 0 && mapId == homeMapId) return false;
            return isDie || hp <= 0 || statusMe == 14;
        }

        public static bool IsDead
        {
            get
            {
                Char me = Me;
                if (me == null) return false;
                int homeMap = me.cgender + 21;
                if (me.cHP > 0 && TileMap.mapID == homeMap)
                {
                    if (me.isDie || me.meDead || me.statusMe == 14)
                    {
                        me.isDie = false;
                        me.meDead = false;
                        Char.isLockKey = false;
                        if (me.statusMe == 14) me.statusMe = 1;
                    }
                    return false;
                }
                return EvaluateIsDeadPure(me.isDie, me.cHP, me.statusMe, TileMap.mapID, homeMap);
            }
        }

        public static int HpPercent
        {
            get
            {
                Char me = Me;
                if (me == null || me.cHPFull <= 0) return 0;
                return (int)System.Math.Clamp(me.cHP * 100L / me.cHPFull, 0, 100);
            }
        }

        public static int MpPercent
        {
            get
            {
                Char me = Me;
                if (me == null || me.cMPFull <= 0) return 0;
                return (int)System.Math.Clamp(me.cMP * 100L / me.cMPFull, 0, 100);
            }
        }

        public static int FreeBagSlots()
        {
            Item[] bag = Me?.arrItemBag;
            if (bag == null) return 0;
            int free = 0;
            for (int i = 0; i < bag.Length; i++)
                if (bag[i] == null) free++;
            return free;
        }

        public static bool IsBagFull() => FreeBagSlots() == 0 && Me?.arrItemBag != null;

        public static int FindBagIndexByTemplate(int templateId)
        {
            Item[] bag = Me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
                if (bag[i]?.template != null && bag[i].template.id == templateId)
                    return i;
            return -1;
        }

        public static int CountItemByTemplate(int templateId)
        {
            Item[] bag = Me?.arrItemBag;
            if (bag == null) return 0;
            int total = 0;
            for (int i = 0; i < bag.Length; i++)
                if (bag[i]?.template != null && bag[i].template.id == templateId)
                    total += System.Math.Max(1, bag[i].quantity);
            return total;
        }

        public static int FindBagIndexByName(string foldedNeedle)
        {
            Item[] bag = Me?.arrItemBag;
            if (bag == null || string.IsNullOrEmpty(foldedNeedle)) return -1;
            string needle = ModConfig.Fold(foldedNeedle);
            for (int i = 0; i < bag.Length; i++)
            {
                string name = bag[i]?.template?.name;
                if (!string.IsNullOrEmpty(name) && ModConfig.Fold(name).Contains(needle, StringComparison.Ordinal))
                    return i;
            }
            return -1;
        }

        public static bool UseBagItem(int bagIndex)
        {
            if (bagIndex < 0 || !InGame || IsDead) return false;
            if (!ActionGate.TryPass(ActionChannel.Item)) return false;
            Service.gI().useItem(0, 1, (sbyte)bagIndex, -1);
            return true;
        }

        public static bool UseItemByTemplate(int templateId)
        {
            int idx = FindBagIndexByTemplate(templateId);
            return idx >= 0 && UseBagItem(idx);
        }

        public const long BeanCooldownMs = 10000L;

        public static bool HasBeanInBag()
        {
            Item[] bag = Me?.arrItemBag;
            if (bag == null) return false;
            for (int i = 0; i < bag.Length; i++)
                if (bag[i]?.template != null && bag[i].template.type == 6)
                    return true;
            return false;
        }

        /// <summary>Kiểm tra thuần điều kiện ăn đậu khớp GameScr.doUseHP() (10s cooldown, không bị choáng/mù/trói, có đậu type 6).</summary>
        public static bool EvaluateBeanReady(bool isDead, bool isCrowdControlled, bool hasBean, long gameNowMs, long lastUsePotionMs)
        {
            if (isDead || isCrowdControlled || !hasBean) return false;
            return gameNowMs - lastUsePotionMs >= BeanCooldownMs;
        }

        public static bool CanUseBeanNow()
        {
            Char me = Me;
            GameScr gs = GameScr.instance;
            if (!InGame || me == null || gs == null) return false;
            bool cc = me.stone || me.blindEff || me.holdEffID > 0;
            return EvaluateBeanReady(IsDead, cc, HasBeanInBag(), mSystem.currentTimeMillis(), gs.LastUsePotionMs);
        }

        public static bool UseBean()
        {
            if (!CanUseBeanNow()) return false;
            if (!ActionGate.TryPass(ActionChannel.Item)) return false;
            GameScr.gI().doUseHP();
            return true;
        }

        public static bool IsSkhItem(Item item)
        {
            if (item?.itemOption == null) return false;
            for (int i = 0; i < item.itemOption.Length; i++)
            {
                ItemOption opt = item.itemOption[i];
                if (opt?.optionTemplate == null) continue;
                int id = opt.optionTemplate.id;
                string fn = ModConfig.Fold(opt.optionTemplate.name ?? "");
                if (Mod.UpSm.UpSmI18n.TryGetSkhSetName(id, fn, out _))
                    return true;
            }
            return false;
        }

        public static int FindFloorY(int x, int startY)
        {
            int y = System.Math.Clamp(startY, 24, System.Math.Max(24, TileMap.pxh - 24));
            for (int probe = y; probe < TileMap.pxh; probe += 24)
                if (TileMap.tileTypeAt(x, probe, TileMap.T_TOP))
                    return probe - (probe % 24);
            for (int probe = 24; probe < TileMap.pxh; probe += 24)
                if (TileMap.tileTypeAt(x, probe, TileMap.T_TOP))
                    return probe - (probe % 24);
            return y;
        }

        /// <summary>
        /// Tính 1 bước di chuyển bị chặn tối đa maxStepPx để tránh bị server kéo ngược.
        /// Khi exact = true (chui cổng / rơi tọa độ), chỉ báo arrived khi đã đúng tọa độ đích (dx==0, dy==0)
        /// để bước cuối vẫn chốt charMove() vào bên trong hitbox [minX..maxX, minY..maxY] của Char.isInWaypoint().
        /// </summary>
        public static (int nextX, int nextY, bool arrived) ComputeStep(int curX, int curY, int dstX, int dstY,
            int maxStepPx = 180, bool exact = false)
        {
            int dx = dstX - curX;
            int dy = dstY - curY;
            if (exact)
            {
                if (dx == 0 && dy == 0)
                    return (dstX, dstY, true);
            }
            else if (System.Math.Abs(dx) <= 24 && System.Math.Abs(dy) <= 36)
            {
                return (dstX, dstY, true);
            }

            int step = System.Math.Clamp(maxStepPx, 48, 360);
            int nx = curX + System.Math.Clamp(dx, -step, step);
            int ny = curY + System.Math.Clamp(dy, -step, step);
            return (nx, ny, false);
        }

        public static int AlignStepYAboveSolidTop(int ny, bool insideTopTile)
            => (insideTopTile && ny > 24 && (ny % 24) != 0) ? ny - (ny % 24) : ny;

        public static int ComputeSafeStepY(int rawY, int surfaceY, bool isFinalExact, bool isAirMap)
            => (!isFinalExact && !isAirMap && surfaceY > 0 && surfaceY < rawY) ? surfaceY : rawY;

        public static int ComputeBoundedStepY(int curY, int rawY, int surfaceY, int maxStepPx, bool isFinalExact, bool isAirMap)
        {
            int step = System.Math.Max(24, maxStepPx);
            int y = rawY;
            if (!isFinalExact && !isAirMap && surfaceY > 0 && surfaceY < rawY && curY - surfaceY <= step)
                y = surfaceY;
            return System.Math.Clamp(y, curY - step, curY + step);
        }

        public static bool CanMoveNow(int statusMe, long nowMs)
            => statusMe != 16 && !IsResetPointSettling(nowMs);

        public static bool IsWithinMoveTolerance(int curX, int curY, int dstX, int dstY)
            => System.Math.Abs(curX - dstX) <= 24 && System.Math.Abs(curY - dstY) <= 36;


        public static Npc FindNpc(int templateId)
        {
            if (GameScr.vNpc == null) return null;
            for (int i = 0; i < GameScr.vNpc.size(); i++)
            {
                Npc n = GameScr.vNpc.elementAt(i) as Npc;
                if (n?.template != null && n.template.npcTemplateId == templateId)
                    return n;
            }
            return null;
        }

        public static Npc FindNpcByName(string foldedNeedle)
        {
            if (GameScr.vNpc == null || string.IsNullOrEmpty(foldedNeedle)) return null;
            string needle = ModConfig.Fold(foldedNeedle);
            for (int i = 0; i < GameScr.vNpc.size(); i++)
            {
                Npc n = GameScr.vNpc.elementAt(i) as Npc;
                string name = n?.template?.name;
                if (!string.IsNullOrEmpty(name) && ModConfig.Fold(name).Contains(needle, StringComparison.Ordinal))
                    return n;
            }
            return null;
        }

        public static bool ApproachAndOpenNpc(Npc npc)
        {
            Char me = Me;
            if (!InGame || me == null || npc == null) return false;
            int cleanY = (npc.cy > 24 && (npc.cy % 24) == 3) ? npc.cy - 3 : npc.cy;
            int fy = (!TileMap.isInAirMap() && TileMap.pxh > 48) ? FindFloorY(npc.cx, cleanY) : cleanY;
            int npcFloorY = (fy > 0 && System.Math.Abs(fy - cleanY) <= 48) ? fy : cleanY;
            int dist = System.Math.Abs(me.cx - npc.cx) + System.Math.Abs(me.cy - npcFloorY);
            if (dist > 60)
            {
                int hop = (TileMap.isOfflineMap() || !GameScr.canAutoPlay) ? 48 : 96;
                MoveToward(npc.cx, npcFloorY, hop, snapFloor: false, exact: false);
                return false;
            }
            if (!ActionGate.TryPass(ActionChannel.Npc)) return false;
            Service.gI().openMenu(npc.template != null ? npc.template.npcTemplateId : npc.npcId);
            return true;
        }

        public static bool ConfirmNpcMenu(short npcId, sbyte select)
        {
            if (!InGame) return false;
            if (!ActionGate.TryPass(ActionChannel.Npc)) return false;
            Service.gI().confirmMenu(npcId, select);
            return true;
        }

        public static string GetCommandText(Command cmd)
        {
            if (cmd == null) return "";
            if (!string.IsNullOrEmpty(cmd.caption)) return cmd.caption;
            return cmd.subCaption != null && cmd.subCaption.Length > 0 ? string.Join(" ", cmd.subCaption) : "";
        }

        public static int FindMenuIndexContains(params string[] foldedHints)
        {
            Menu menu = GameCanvas.menu;
            if (menu == null || !menu.showMenu || menu.menuItems == null || foldedHints == null)
                return -1;

            for (int h = 0; h < foldedHints.Length; h++)
            {
                string needle = ModConfig.Fold(foldedHints[h]);
                if (needle.Length == 0) continue;
                for (int i = 0; i < menu.menuItems.size(); i++)
                {
                    Command cmd = menu.menuItems.elementAt(i) as Command;
                    if (cmd == null) continue;
                    string cap = ModConfig.Fold(GetCommandText(cmd));
                    if (cap.Contains(needle, StringComparison.Ordinal)) return i;
                }
            }
            return -1;
        }

        public static bool SelectMenuContains(params string[] foldedHints)
        {
            int idx = FindMenuIndexContains(foldedHints);
            return idx >= 0 && SelectMenuIndex(idx);
        }

        public static bool SelectMenuIndex(int index)
            => SelectMenuIndexCore(GameCanvas.menu, index, cmd => cmd?.performAction());

        public static bool SelectMenuIndexCore(Menu menu, int index, Action<Command> invokeCmd)
        {
            if (menu == null || !menu.showMenu || menu.menuItems == null) return false;
            if (index < 0 || index >= menu.menuItems.size()) return false;
            if (!ActionGate.TryPass(ActionChannel.Npc)) return false;
            Command cmd = menu.menuItems.elementAt(index) as Command;
            // Đóng menu trước khi gọi performAction() (khớp Menu.doCloseMenu): tránh Menu.startAt() drop menu kế tiếp
            // khi showMenu vẫn true và tránh spam confirmMenu lặp lại cùng 1 menu cũ.
            menu.menuSelectedItem = index;
            menu.showMenu = false;
            InfoDlg.hide();
            if (GameCanvas.panel != null) GameCanvas.panel.cp = null;
            if (GameCanvas.panel2 != null) GameCanvas.panel2.cp = null;
            ChatPopup.currChatPopup = null;
            Char.chatPopup = null;
            invokeCmd?.Invoke(cmd);
            return true;
        }

        public static void CloseMenu()
        {
            Menu menu = GameCanvas.menu;
            if (menu == null || !menu.showMenu) return;
            menu.showMenu = false;
            InfoDlg.hide();
            if (GameCanvas.panel != null) GameCanvas.panel.cp = null;
            if (GameCanvas.panel2 != null) GameCanvas.panel2.cp = null;
            ChatPopup.currChatPopup = null;
            Char.chatPopup = null;
        }

        public static bool RequestZoneList()
        {
            if (!InGame) return false;
            if (!ActionGate.TryPass(ActionChannel.Zone)) return false;
            Service.gI().openUIZone();
            return true;
        }

        public static int PickBestZone(int maxPlayersAllowed = -1, bool excludeCurrent = true)
        {
            GameScr gs = GameScr.gI();
            if (gs?.zones == null || gs.numPlayer == null) return -1;

            int bestZone = -1;
            int bestCount = int.MaxValue;
            int len = System.Math.Min(gs.zones.Length, gs.numPlayer.Length);
            for (int i = 0; i < len; i++)
            {
                int z = gs.zones[i];
                if (excludeCurrent && z == TileMap.zoneID) continue;
                int count = gs.numPlayer[i];
                int cap = (gs.maxPlayer != null && i < gs.maxPlayer.Length) ? gs.maxPlayer[i] : 15;
                if (count >= cap) continue;
                if (maxPlayersAllowed >= 0 && count > maxPlayersAllowed) continue;
                if (count < bestCount) { bestCount = count; bestZone = z; }
            }
            return bestZone;
        }

        public static int PickResyncZone(int currentZone, int bestAvailableZone)
        {
            if (bestAvailableZone >= 0 && bestAvailableZone != currentZone) return bestAvailableZone;
            return currentZone == 0 ? 1 : 0;
        }

        public static bool ChangeZone(int zoneId)
        {
            if (!InGame || zoneId < 0 || zoneId == TileMap.zoneID) return false;
            if (!ActionGate.TryPass(ActionChannel.Zone)) return false;
            Service.gI().requestChangeZone(zoneId, -1);
            return true;
        }

        public static Mob FindNearestAliveMob(int templateId = -1)
        {
            Char me = Me;
            if (me == null || GameScr.vMob == null) return null;
            Mob best = null;
            int bestDist = int.MaxValue;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (m == null || m.isDie || m.hp <= 0 || m.status == 0 || m.status == 1) continue;
                if (templateId >= 0 && m.templateId != templateId) continue;
                int d = System.Math.Abs(me.cx - m.x) + System.Math.Abs(me.cy - m.y);
                if (d < bestDist) { bestDist = d; best = m; }
            }
            return best;
        }

        public static bool PickNearestItem(int maxDistPx = 180)
        {
            Char me = Me;
            if (!InGame || IsDead || me == null || GameScr.vItemMap == null) return false;
            ItemMap best = null;
            int bestDist = int.MaxValue;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap it = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (it == null) continue;
                if (it.playerId != -1 && it.playerId != me.charID) continue;
                int d = System.Math.Abs(me.cx - it.x) + System.Math.Abs(me.cy - it.y);
                if (d <= maxDistPx && d < bestDist) { bestDist = d; best = it; }
            }
            if (best == null) return false;
            if (!ActionGate.TryPass(ActionChannel.Item)) return false;
            Service.gI().pickItem(best.itemMapID);
            return true;
        }

        public static bool IsSkillReady(Skill s, int staleHits = 0)
        {
            Char me = Me;
            if (s == null || me == null || s.paintCanNotUseSkill) return false;
            long needMp = s.template != null && s.template.manaUseType == 2
                ? 1L
                : (s.template != null && s.template.manaUseType == 1
                    ? (me.cMPFull * s.manaUse) / 100L
                    : s.manaUse);
            if (me.cMP < needMp) return false;
            long effCd = ComputeEffectiveSkillCooldownMs(s.coolDown, s.template?.type ?? 1, s.template?.id ?? 0, staleHits);
            return mSystem.currentTimeMillis() - s.lastTimeUseThisSkill >= effCd;
        }

        public static bool SelectSkillByTemplate(int skillTemplateId)
        {
            Char me = Me;
            if (me?.vSkill == null) return false;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                Skill s = me.vSkill.elementAt(i) as Skill;
                if (s?.template != null && s.template.id == skillTemplateId)
                {
                    GameScr.gI().doSelectSkill(s, isShortcut: true);
                    return true;
                }
            }
            return false;
        }

        public static bool AttackMob(Mob mob, bool showAnim = false)
        {
            if (mob == null) return false;
            var targets = new MyVector();
            targets.addElement(mob);
            return AttackMobs(targets, showAnim);
        }

        public static bool AttackMobs(MyVector targets, bool showAnim = false, long minGapMs = MinGlobalAttackGapMs, int staleHits = 0)
        {
            Char me = Me;
            if (!InGame || IsDead || me == null || targets == null || targets.size() == 0) return false;
            Mob primary = targets.elementAt(0) as Mob;
            if (primary == null || (primary.isDie && primary.status != 5) || primary.hp <= 0) return false;
            long nowMs = Environment.TickCount64;
            if (!CanFireGlobalAttack(nowMs, minGapMs)) return false;
            if (me.myskill != null && !IsSkillReady(me.myskill, staleHits)) return false;
            if (!ActionGate.TryPass(ActionChannel.Combat, nowMs)) return false;

            if (!showAnim)
            {
                me.skillPaint = null;
                me.currentMovePoint = null;
                me.endMovePointCommand = null;
            }
            if (me.cx != me.cxSend || me.cy != me.cySend)
                Service.gI().charMove();

            me.mobFocus = primary;
            Skill sk = me.myskill;
            int tid = sk?.template?.id ?? -1;
            int stype = sk?.template?.type ?? 1;
            if (stype == 4 && tid >= 0)
            {
                Service.gI().new_skill_not_focus((sbyte)tid, (sbyte)me.cdir, (short)primary.x, (short)primary.y);
            }
            else
            {
                if (tid == 10 || tid == 11)
                    Service.gI().skill_not_focus(4);
                Service.gI().sendPlayerAttack(targets, new MyVector(), 1);
            }
            if (sk != null)
            {
                sk.lastTimeUseThisSkill = mSystem.currentTimeMillis();
                if (showAnim && PresentationState.Active && !EcoRender.IsBlackout)
                    me.PlayVisualAttackAnim(sk.skillId);
            }
            MarkGlobalAttackSent(nowMs);
            return true;
        }

        public static bool ReviveToHome()
        {
            if (!IsDead) return false;
            if (!ActionGate.TryPass(ActionChannel.Npc)) return false;
            Service.gI().returnTownFromDead();
            return true;
        }

        public static bool SubmitCaptchaAnswer(string code)
            => CaptchaSender.Instance.EnqueueAnswer(code, requireActiveCaptcha: true);
    }
}
