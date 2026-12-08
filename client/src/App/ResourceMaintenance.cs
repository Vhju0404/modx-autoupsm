using System;

internal sealed class ResourceMaintenance
{
    private long nextSweep;
    private long nextTrim;
    private long nextGcAt;
    private long lastCompactedHeapBytes;

    internal void Tick(long now)
    {
        if (now < nextSweep) return;
        nextSweep = now + 2000;

        bool visible = PresentationState.Active;
        bool isStanding = false;
        Char my = Char.myCharz();
        if (my != null && (my.statusMe == 1 || my.statusMe == 6))
        {
            isStanding = true;
        }

        // Giữ RAM mỗi tab có hình gọn 5-10MB: chỉ chạy Gen2 GC khi heap thực sự phình thêm >= 4MB
        // (không kéo các bảng tĩnh ItemTemplates/parts vào WorkingSet mỗi 6s), kết hợp TrimWorkingSetOnly 0.2ms mỗi 4s.
        bool ecoTight = ModKit.EcoRender.Mode >= ModKit.EcoMode.Grid;
        long idleThreshold = (!visible && isStanding) ? 3000 : (ecoTight ? 4000 : 8000);

        SmallImage.TrimUnused(now, idleThreshold);
        ImgByName.TrimUnused(now, idleThreshold);
        Effect.TrimUnused();
        bool hasMabu = false;
        for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            if (GameScr.vCharInMap.elementAt(i) is Assets.src.g.Mabu) { hasMabu = true; break; }
        if (!hasMabu) Assets.src.g.Mabu.ReleaseSharedVisuals();
        Mob.TrimUnusedData(now);
        Image.TrimUnusedMetadata();
        WaveAudioEngine.Current?.TrimUnused(now);

        if (!visible && isStanding && now >= nextTrim)
        {
            nextTrim = now + 15000;
            Image.EvictUnusedRegionsImmediately();
            HiddenMemoryCleanup.CompactAndTrimWorkingSet();
            lastCompactedHeapBytes = GC.GetTotalMemory(false);
        }
        else if (visible && now >= nextTrim)
        {
            nextTrim = now + 4000;
            long curHeap = GC.GetTotalMemory(false);
            long delta = ecoTight ? 4L * 1024 * 1024 : 5L * 1024 * 1024;
            long initialCap = ecoTight ? 9L * 1024 * 1024 : 11L * 1024 * 1024;
            long threshold = lastCompactedHeapBytes > 0
                ? lastCompactedHeapBytes + delta
                : initialCap;
            if (now >= nextGcAt && curHeap > threshold)
            {
                nextGcAt = now + 22000;
                GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
                lastCompactedHeapBytes = GC.GetTotalMemory(false);
            }
            if (!ModKit.EcoRender.IsWindowFocused)
                HiddenMemoryCleanup.TrimWorkingSetOnly();
        }
    }

    internal static void DoMapOrZoneCleanup(long now, bool mapChanged)
    {
        SmallImage.CleanUnusedIcons();
        ImgByName.PurgeUnused();
        Effect.TrimUnused();
        Image.TrimUnusedMetadata();
        if (!PresentationState.Active)
        {
            Image.EvictUnusedRegionsImmediately();
            HiddenMemoryCleanup.CompactAndTrimWorkingSet();
        }
        else if (mapChanged)
        {
            if (GC.GetTotalMemory(false) > 20L * 1024 * 1024)
                GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
            HiddenMemoryCleanup.TrimWorkingSetOnly();
        }
    }
}

