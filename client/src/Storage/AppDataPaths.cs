using System;
using System.IO;

internal static class AppDataPaths
{
    private const string PrimaryOverrideVariable = "NRO250_DATA_DIR";
    private static readonly string root = ResolveRoot();

    internal static string Root => root;
    internal static string Cache => Path.Combine(root, "cache");
    internal static string Logs => Path.Combine(root, "logs");

    private static string ResolveRoot()
    {
        string overridePath = Environment.GetEnvironmentVariable(PrimaryOverrideVariable);
        if (!string.IsNullOrWhiteSpace(overridePath))
            return Path.GetFullPath(overridePath);

        string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        if (!string.IsNullOrWhiteSpace(local))
        {
            string primary = Path.Combine(local, "NroClient250");
            try
            {
                Directory.CreateDirectory(primary);
                return primary;
            }
            catch { }
        }
        string fallback = Path.Combine(AppContext.BaseDirectory, "cache_data");
        try { Directory.CreateDirectory(fallback); } catch { }
        return fallback;
    }
}
