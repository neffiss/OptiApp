using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using Microsoft.Win32;

public class Game
{
    public string Name { get; set; }
    public string Root;
    public string Exe;
    public List<string> Upscalers = new List<string>();
    public List<string> FrameGen = new List<string>();
    public List<string> AntiCheats = new List<string>();
    public string SteamId;
    public bool AntiCheat { get { return AntiCheats.Count > 0; } }
    public string AntiCheatBadge { get { return AntiCheat ? "⚠ " + AntiCheatNames : ""; } }
    public string AntiCheatNames { get { return string.Join(", ", AntiCheats.Select(a => a == Scanner.UnknownAntiCheat ? L.T("Tanınmayan koruma") : a)); } }
    public string CoverFile, HeroFile;
    public object Thumb { get; set; } // set by the UI

    public string Dir { get { return Path.GetDirectoryName(Exe); } }
    public string Installed { get { return Installer.InstalledVersion(Dir); } }
    public string Badge
    {
        get
        {
            if (Installed != null) return "OptiScaler " + Installed + (Outdated ? " → " + Package.Latest : "");
            return string.Join(", ", Upscalers.Concat(FrameGen));
        }
    }
    public bool Outdated { get { return Installed != null && Package.Latest != null && Installed != Package.Latest; } }
    public int Rank { get { return Installed != null ? 0 : Upscalers.Count > 0 ? 1 : 2; } }
    public string Group { get { return new[] { L.T("Kurulu"), L.T("Kurulabilir"), L.T("Destek bulunamadı") }[Rank]; } }
}

public static class Scanner
{
    static readonly Regex NotGameExe = new Regex(
        "unins|crash|redist|setup|install|launcher|helper|report|anticheat|battleye|beservice|^be_|vc_|dotnet|dxweb|cefprocess|webengine",
        RegexOptions.IgnoreCase);

    public const string UnknownAntiCheat = "Unknown (Custom)"; // the label AntiCheatList uses

    // File names (lower case) each anti-cheat ships next to the game. Labels match AntiCheatList so both sources merge.
    static readonly KeyValuePair<string, Regex>[] AntiCheatFiles = new Dictionary<string, string>
    {
        { "Easy Anti-Cheat", "easyanticheat" },
        { "BattlEye", "^(beservice|beclient|bedaisy|battleye)" },
        { "EA anticheat", @"^eaanticheat" },
        { "RICOCHET", @"^randgrid\.sys$" },
        { "nProtect GameGuard", @"^(gameguard|gamemon(64)?|npggnt)\.des$" },
        { "XIGNCODE3", @"^xigncode|\.xem$" },
        { "Anti-Cheat Expert", @"^(ace-(base|core|game|safe|setup)|sguard|anticheatexpert)" },
        { "PunkBuster", @"^(pbsvc|pbcl|pbsv|pnkbstr)" },
        { "miHoYo Protect", @"^(mhyprot|hoyokprotect)" },
        { "NEAC Protect", @"^neac(client|protect|safe)" },
        { "Denuvo Anti-Cheat", @"denuvo.?anti.?cheat" },
        { "EQU8", @"^equ8" },
        { "X-Trap", @"^xtrap" },
        { "AhnLab HackShield", @"^(hshield|ehsvc\.dll)" },
        { UnknownAntiCheat, @"anti.?cheat.*\.(exe|dll|sys)$" }, // last: only used when nothing above matches the file
    }.Select(p => new KeyValuePair<string, Regex>(p.Key, new Regex(p.Value))).ToArray();

    static string FrameGenOf(string n)
    {
        if (!n.EndsWith(".dll")) return null;
        return n == "nvngx_dlssg.dll" || n == "sl.dlss_g.dll" ? "DLSS FG"
            : n == "libxess_fg.dll" ? "XeSS FG"
            : n.StartsWith("amd_fidelityfx_framegeneration") || n.StartsWith("ffx_frameinterpolation") ? "FSR FG" : null;
    }

    static string UpscalerOf(string n)
    {
        if (!n.EndsWith(".dll")) return null;
        return n == "nvngx_dlss.dll" ? "DLSS" : n.StartsWith("libxess") ? "XeSS"
            : n.StartsWith("amd_fidelityfx") || n.StartsWith("ffx_fsr") ? "FSR" : null;
    }

    static void AddOnce(List<string> list, string item)
    {
        if (item != null && !list.Contains(item, StringComparer.OrdinalIgnoreCase)) list.Add(item);
    }

    /// Adds what the public list knows about this game; catches protections that leave no files, such as VAC.
    public static void AddListed(Game game, Dictionary<string, List<string>> listed)
    {
        List<string> found;
        foreach (var key in new[] { "steam:" + game.SteamId, AntiCheatList.NameKey(game.Name) })
            if (listed.TryGetValue(key, out found)) foreach (var ac in found) AddOnce(game.AntiCheats, ac);
    }

    public static List<Game> ScanAll(string manualList)
    {
        var games = new List<Game>();
        foreach (var src in SteamGames().Concat(EpicGames()).Concat(GogGames()))
        {
            if (games.Any(g => g.Root.Equals(src.Root, StringComparison.OrdinalIgnoreCase))) continue;
            var game = Inspect(src.Name, src.Root, null);
            if (game == null) continue;
            game.CoverFile = src.CoverFile;
            game.HeroFile = src.HeroFile;
            game.SteamId = src.SteamId;
            games.Add(game);
        }
        if (File.Exists(manualList))
            foreach (var exe in File.ReadAllLines(manualList).Where(File.Exists))
                if (!games.Any(g => g.Exe.Equals(exe, StringComparison.OrdinalIgnoreCase)))
                    games.Add(Inspect(Path.GetFileNameWithoutExtension(exe), Path.GetDirectoryName(exe), exe));
        return games;
    }

    public static Game Inspect(string name, string root, string exe)
    {
        var game = new Game { Name = name, Root = root };
        var exes = new List<FileInfo>();
        string installedDir = null;
        var files = Walk(new DirectoryInfo(root)).ToList();
        foreach (var f in files)
        {
            var n = f.Name.ToLowerInvariant();
            if (n == Installer.ManifestName.ToLowerInvariant()) installedDir = f.DirectoryName;
            if (n.EndsWith(".exe") && !NotGameExe.IsMatch(n) && f.FullName.IndexOf("\\Engine\\", StringComparison.OrdinalIgnoreCase) < 0)
                exes.Add(f);
            AddOnce(game.AntiCheats, AntiCheatFiles.Where(p => p.Value.IsMatch(n)).Select(p => p.Key).FirstOrDefault());
        }
        // Files we installed ourselves must not count as the game's own upscaler support.
        var ours = installedDir == null ? new HashSet<string>() : Installer.CreatedFiles(installedDir);
        foreach (var f in files)
        {
            if (ours.Contains(f.FullName.ToLowerInvariant())) continue;
            var n = f.Name.ToLowerInvariant();
            var fg = FrameGenOf(n);
            AddOnce(game.FrameGen, fg);
            if (fg == null) AddOnce(game.Upscalers, UpscalerOf(n));
        }
        game.Exe = exe ?? exes
            .OrderByDescending(f => f.DirectoryName.Equals(installedDir, StringComparison.OrdinalIgnoreCase))
            .ThenByDescending(f => f.Name.IndexOf("-Shipping", StringComparison.OrdinalIgnoreCase) >= 0)
            .ThenByDescending(f => f.Length)
            .Select(f => f.FullName).FirstOrDefault();
        return game.Exe == null ? null : game;
    }

    /// Steam keeps artwork either directly in the app's cache folder or one hashed folder below it.
    static string Art(string dir, params string[] names)
    {
        return Directory.Exists(dir) ? names.SelectMany(n => Directory.GetFiles(dir, n, SearchOption.AllDirectories)).FirstOrDefault() : null;
    }

    static IEnumerable<FileInfo> Walk(DirectoryInfo dir)
    {
        FileSystemInfo[] items;
        try { items = dir.GetFileSystemInfos(); }
        catch (IOException) { yield break; }
        catch (UnauthorizedAccessException) { yield break; }
        foreach (var item in items)
        {
            var file = item as FileInfo;
            if (file != null) yield return file;
            else if ((item.Attributes & FileAttributes.ReparsePoint) == 0)
                foreach (var f in Walk((DirectoryInfo)item)) yield return f;
        }
    }

    static IEnumerable<Game> SteamGames()
    {
        var steam = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Valve\Steam", "SteamPath", null) as string;
        var vdf = steam == null ? "" : Path.Combine(steam, @"steamapps\libraryfolders.vdf");
        if (!File.Exists(vdf)) yield break;
        foreach (Match lib in Regex.Matches(File.ReadAllText(vdf), "\"path\"\\s+\"([^\"]+)\""))
        {
            var apps = Path.Combine(lib.Groups[1].Value.Replace(@"\\", @"\"), "steamapps");
            if (!Directory.Exists(apps)) continue;
            foreach (var acf in Directory.GetFiles(apps, "appmanifest_*.acf"))
            {
                if (acf.EndsWith("_228980.acf")) continue; // Steamworks redistributables
                var text = File.ReadAllText(acf);
                var name = Regex.Match(text, "\"name\"\\s+\"([^\"]+)\"").Groups[1].Value;
                var dir = Regex.Match(text, "\"installdir\"\\s+\"([^\"]+)\"").Groups[1].Value;
                var root = Path.Combine(apps, "common", dir);
                if (dir == "" || !Directory.Exists(root)) continue;
                var id = Path.GetFileNameWithoutExtension(acf).Substring("appmanifest_".Length);
                var art = Path.Combine(steam, @"appcache\librarycache", id);
                yield return new Game { Name = name, Root = root, SteamId = id, CoverFile = Art(art, "library_600x900.jpg", "library_capsule.jpg"), HeroFile = Art(art, "library_hero.jpg") };
            }
        }
    }

    static IEnumerable<Game> EpicGames()
    {
        var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), @"Epic\EpicGamesLauncher\Data\Manifests");
        if (!Directory.Exists(dir)) yield break;
        foreach (var item in Directory.GetFiles(dir, "*.item"))
        {
            Dictionary<string, object> json;
            try { json = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(File.ReadAllText(item)); }
            catch (ArgumentException) { continue; }
            object name, root;
            if (json != null && json.TryGetValue("DisplayName", out name) && json.TryGetValue("InstallLocation", out root) && Directory.Exists(root as string))
                yield return new Game { Name = (string)name, Root = Path.GetFullPath((string)root) };
        }
    }

    static IEnumerable<Game> GogGames()
    {
        using (var key = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\WOW6432Node\GOG.com\Games"))
        {
            if (key == null) yield break;
            foreach (var id in key.GetSubKeyNames())
                using (var g = key.OpenSubKey(id))
                {
                    var name = g.GetValue("gameName") as string;
                    var root = g.GetValue("path") as string;
                    if (name != null && Directory.Exists(root)) yield return new Game { Name = name, Root = root };
                }
        }
    }
}

class QuickWebClient : WebClient
{
    protected override WebRequest GetWebRequest(Uri address)
    {
        var request = base.GetWebRequest(address);
        request.Timeout = 8000; // the user is waiting; only applies to synchronous calls
        return request;
    }
}

/// The community list behind areweanticheatyet.com (MIT). The whole file is fetched, so nothing about the user's games is sent.
public static class AntiCheatList
{
    const string Url = "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/HEAD/games.json";

    public static string NameKey(string name)
    {
        return "name:" + new string(name.ToLowerInvariant().Where(char.IsLetterOrDigit).ToArray());
    }

    /// Returns null when the list was never downloaded and cannot be now.
    public static Dictionary<string, List<string>> Load(string cacheFile)
    {
        if (!File.Exists(cacheFile) || File.GetLastWriteTimeUtc(cacheFile) < DateTime.UtcNow.AddDays(-1))
        {
            try
            {
                ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
                using (var web = new QuickWebClient { Encoding = Encoding.UTF8 })
                {
                    web.Headers["User-Agent"] = "OptiApp";
                    var json = web.DownloadString(Url);
                    var parsed = Parse(json); // a broken download must not replace a good cache
                    Directory.CreateDirectory(Path.GetDirectoryName(cacheFile));
                    File.WriteAllText(cacheFile, json);
                    return parsed;
                }
            }
            catch (Exception) { } // offline or changed format: fall back to the older copy
        }
        try { return Parse(File.ReadAllText(cacheFile)); }
        catch (Exception) { return null; }
    }

    public static Dictionary<string, List<string>> Parse(string json)
    {
        var result = new Dictionary<string, List<string>>();
        foreach (var g in new JavaScriptSerializer { MaxJsonLength = int.MaxValue }.Deserialize<List<Dictionary<string, object>>>(json))
        {
            var names = ((System.Collections.ArrayList)g["anticheats"]).Cast<string>().ToList();
            if (names.Count == 0) continue;
            var keys = new List<string> { NameKey((string)g["name"]) };
            object ids, steam;
            if (g.TryGetValue("storeIds", out ids) && ids is Dictionary<string, object> && ((Dictionary<string, object>)ids).TryGetValue("steam", out steam))
                keys.Add("steam:" + steam);
            foreach (var key in keys)
            {
                if (!result.ContainsKey(key)) result[key] = new List<string>();
                result[key].AddRange(names);
            }
        }
        return result;
    }
}

public static class Installer
{
    public const string ManifestName = "OptiApp.manifest";
    const string Bak = ".optiapp-bak", Tmp = ".optiapp-tmp", Ini = "OptiScaler.ini";
    public static readonly string[] DllNames = { "dxgi.dll", "winmm.dll", "version.dll", "dbghelp.dll", "d3d12.dll", "wininet.dll", "winhttp.dll" };
    static readonly string[] Logs = { "OptiScaler.log", "fakenvapi.log", "dlssg_to_fsr3.log" };

    public static string InstalledVersion(string dir)
    {
        var m = Path.Combine(dir, ManifestName);
        return File.Exists(m) ? File.ReadLines(m).First() : null;
    }

    public const int InsertKey = 0x2D; // OptiScaler's default; keys are Windows virtual-key codes
    static readonly Regex MenuKeyLine = new Regex(@"^ShortcutKey[ \t]*=[ \t]*([^\r\n]*)", RegexOptions.Multiline);

    /// Reads "0x77" or "119"; anything else, such as "auto", is the default key.
    public static int ParseKey(string text)
    {
        text = text.Trim();
        int key;
        var hex = text.StartsWith("0x", StringComparison.OrdinalIgnoreCase);
        var ok = int.TryParse(hex ? text.Substring(2) : text, hex ? NumberStyles.AllowHexSpecifier : NumberStyles.None, CultureInfo.InvariantCulture, out key);
        return ok && key > 0 && key < 0xFF ? key : InsertKey;
    }

    /// The key that opens OptiScaler's menu in this game.
    public static int MenuKey(string dir)
    {
        var ini = Path.Combine(dir, Ini);
        return ParseKey(File.Exists(ini) ? MenuKeyLine.Match(File.ReadAllText(ini)).Groups[1].Value : "");
    }

    public static void SetMenuKey(string dir, int key)
    {
        var ini = Path.Combine(dir, Ini);
        if (File.Exists(ini)) File.WriteAllText(ini, MenuKeyLine.Replace(File.ReadAllText(ini), "ShortcutKey=0x" + key.ToString("X2")));
    }

    static IEnumerable<string[]> Entries(string dir)
    {
        return File.ReadAllLines(Path.Combine(dir, ManifestName)).Skip(1).Select(l => l.Split('\t'));
    }

    /// The file name OptiScaler was installed under.
    public static string InstalledDll(string dir)
    {
        return Entries(dir).Select(p => p[2]).FirstOrDefault(DllNames.Contains) ?? DllNames[0];
    }

    /// Call before changing an existing install: a running game would otherwise leave it half removed.
    public static void EnsureNotInUse(string dir)
    {
        foreach (var file in Entries(dir).Where(p => p[0] != "D").Select(p => Path.Combine(dir, p[2])).Where(File.Exists))
        {
            try { using (File.Open(file, FileMode.Open, FileAccess.ReadWrite, FileShare.None)) { } }
            catch (IOException) { throw new InvalidOperationException(L.T("Oyunun dosyaları kullanımda. Oyunu kapatıp tekrar dene.")); }
        }
    }

    public static HashSet<string> CreatedFiles(string dir)
    {
        return new HashSet<string>(Entries(dir).Where(p => p[0] == "C").Select(p => Path.Combine(dir, p[2]).ToLowerInvariant()));
    }

    public static bool IsX64(string exe)
    {
        using (var r = new BinaryReader(File.OpenRead(exe)))
        {
            if (r.BaseStream.Length < 0x40 || r.ReadUInt16() != 0x5A4D) return false;
            r.BaseStream.Position = 0x3C;
            r.BaseStream.Position = r.ReadUInt32() + 4;
            return r.BaseStream.Position + 2 <= r.BaseStream.Length && r.ReadUInt16() == 0x8664;
        }
    }

    /// An OptiScaler copy that this app did not install, or null.
    public static string ForeignInstall(string dir)
    {
        if (InstalledVersion(dir) != null) return null;
        return DllNames.Concat(new[] { "OptiScaler.asi" }).FirstOrDefault(n =>
        {
            var p = Path.Combine(dir, n);
            return File.Exists(p) && "OptiScaler.dll".Equals(FileVersionInfo.GetVersionInfo(p).OriginalFilename, StringComparison.OrdinalIgnoreCase);
        });
    }

    public static void Install(string package, string version, string dir, string dllName)
    {
        var keepIni = InstalledVersion(dir) != null;
        if (keepIni)
        {
            EnsureNotInUse(dir);
            Uninstall(dir, true);
        }

        var copies = new List<string[]>(); // source, relative target
        foreach (var src in Directory.GetFiles(package, "*", SearchOption.AllDirectories))
        {
            var rel = src.Substring(package.TrimEnd('\\').Length + 1);
            if (rel.StartsWith("!!") || rel.StartsWith("setup_", StringComparison.OrdinalIgnoreCase)) continue;
            copies.Add(new[] { src, rel.Equals("OptiScaler.dll", StringComparison.OrdinalIgnoreCase) ? dllName : rel });
        }

        // The whole plan is on disk before the first change, so an interrupted install can still be undone.
        var plan = new List<string> { version };
        foreach (var sub in Directory.GetDirectories(package, "*", SearchOption.AllDirectories).Select(d => d.Substring(package.TrimEnd('\\').Length + 1)))
            if (!Directory.Exists(Path.Combine(dir, sub))) plan.Add("D\t\t" + sub);
        foreach (var c in copies)
        {
            var isKeptIni = keepIni && c[1].Equals(Ini, StringComparison.OrdinalIgnoreCase);
            plan.Add((File.Exists(Path.Combine(dir, c[1])) && !isKeptIni ? "B" : "C") + "\t" + Hash(c[0]) + "\t" + c[1]);
        }
        File.WriteAllLines(Path.Combine(dir, ManifestName), plan);

        try
        {
            foreach (var c in copies)
            {
                var dst = Path.Combine(dir, c[1]);
                if (keepIni && c[1].Equals(Ini, StringComparison.OrdinalIgnoreCase) && File.Exists(dst)) continue;
                Directory.CreateDirectory(Path.GetDirectoryName(dst));
                File.Copy(c[0], dst + Tmp, true);
                if (File.Exists(dst)) File.Move(dst, dst + Bak);
                File.Move(dst + Tmp, dst);
            }
        }
        catch
        {
            Uninstall(dir, keepIni);
            throw;
        }
    }

    public static void Uninstall(string dir, bool keepIni)
    {
        var manifest = Path.Combine(dir, ManifestName);
        var root = Path.GetFullPath(dir).TrimEnd('\\') + "\\";
        var dirs = new List<string>();
        foreach (var p in Entries(dir))
        {
            var path = Path.GetFullPath(Path.Combine(root, p[2]));
            if (!path.StartsWith(root, StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException(L.T("Geçersiz kayıt: {0}", p[2]));
            if (p[0] == "D") { dirs.Add(path); continue; }

            if (!Directory.Exists(Path.GetDirectoryName(path))) continue; // install stopped before this folder; File.Delete would throw
            File.Delete(path + Tmp);
            var isIni = p[2].Equals(Ini, StringComparison.OrdinalIgnoreCase);
            if (keepIni && isIni && p[0] == "C") continue;
            var hasBackup = File.Exists(path + Bak);
            if (p[0] == "B" && !hasBackup) continue; // never replaced, or already restored
            // A changed file means a game update replaced ours: keep the game's newer copy.
            var ours = File.Exists(path) && (path.EndsWith(".ini", StringComparison.OrdinalIgnoreCase) || Hash(path) == p[1]);
            if (ours) File.Delete(path);
            if (!hasBackup) continue;
            if (File.Exists(path)) File.Delete(path + Bak);
            else File.Move(path + Bak, path);
        }
        foreach (var log in Logs) File.Delete(Path.Combine(dir, log));
        foreach (var d in dirs.OrderByDescending(d => d.Length))
            if (Directory.Exists(d) && !Directory.EnumerateFileSystemEntries(d).Any()) Directory.Delete(d);
        File.Delete(manifest);
    }

    public static string Hash(string file)
    {
        using (var sha = SHA256.Create())
        using (var s = File.OpenRead(file))
            return BitConverter.ToString(sha.ComputeHash(s)).Replace("-", "").ToLowerInvariant();
    }
}

/// Fetches the latest stable OptiScaler from its official GitHub releases into a local cache.
public static class Package
{
    const string Repo = "optiscaler/OptiScaler";

    /// Newest stable version seen on GitHub in this run, or null.
    public static string Latest;

    public static Dictionary<string, object> ReadRelease()
    {
        ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
        using (var web = new QuickWebClient { Encoding = Encoding.UTF8 })
        {
            web.Headers["User-Agent"] = "OptiApp";
            var json = web.DownloadString("https://api.github.com/repos/" + Repo + "/releases/latest");
            var release = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(json);
            var tag = (string)release["tag_name"];
            if (!Regex.IsMatch(tag, @"^v[\w.\-]+$")) throw new InvalidDataException(L.T("Beklenmeyen sürüm adı: {0}", tag));
            Latest = tag;
            return release;
        }
    }

    /// Returns the folder of the extracted package; its name is the version.
    public static async Task<string> GetLatest(string cache, Action<int> progress)
    {
        Directory.CreateDirectory(cache);
        Dictionary<string, object> release;
        try { release = await Task.Run(() => ReadRelease()); }
        catch (WebException)
        {
            var cached = Cached(cache);
            if (cached == null) throw;
            return cached; // offline: use what we already have
        }
        var target = Path.Combine(cache, Latest);
        if (Directory.Exists(target)) return target;

        var asset = ((System.Collections.ArrayList)release["assets"]).Cast<Dictionary<string, object>>()
            .First(a => ((string)a["name"]).EndsWith(".7z", StringComparison.OrdinalIgnoreCase));
        var url = (string)asset["browser_download_url"];
        var digest = asset["digest"] as string;
        if (!url.StartsWith("https://github.com/" + Repo + "/") || digest == null)
            throw new InvalidDataException(L.T("İndirme adresi ya da SHA-256 özeti doğrulanamadı."));

        var archive = Path.Combine(cache, "download.7z");
        using (var web = new WebClient())
        {
            web.Headers["User-Agent"] = "OptiApp";
            web.DownloadProgressChanged += (s, e) => progress(e.ProgressPercentage);
            await web.DownloadFileTaskAsync(url, archive);
        }
        await Task.Run(() =>
        {
            if ("sha256:" + Installer.Hash(archive) != digest) throw new InvalidDataException(L.T("İndirilen dosyanın SHA-256 özeti tutmuyor."));
            Extract(archive, target);
        });
        File.Delete(archive);
        foreach (var old in Directory.GetDirectories(cache, "v*").Where(d => !d.Equals(target, StringComparison.OrdinalIgnoreCase)))
            try { Directory.Delete(old, true); } catch (IOException) { } // only disk space; retried at the next update
        return target;
    }

    /// The newest downloaded package. Once a newer version is known, an older package is not offered as the latest.
    public static string Cached(string cache)
    {
        return new DirectoryInfo(cache).GetDirectories("v*").Where(d => !d.Name.EndsWith(".partial") && (Latest == null || d.Name == Latest))
            .OrderByDescending(d => d.CreationTimeUtc).Select(d => d.FullName).FirstOrDefault();
    }

    // shortcut: relies on Windows' own tar.exe, which opens .7z on Windows 11; bundle 7zr.exe to support Windows 10.
    public static void Extract(string archive, string target)
    {
        var tmp = target.TrimEnd('\\') + ".partial"; // renamed only when complete
        if (Directory.Exists(tmp)) Directory.Delete(tmp, true);
        Directory.CreateDirectory(tmp);
        var psi = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "tar.exe"), "-xf \"" + archive + "\" -C \"" + tmp + "\"")
        { UseShellExecute = false, CreateNoWindow = true, RedirectStandardError = true };
        using (var p = Process.Start(psi))
        {
            var err = p.StandardError.ReadToEnd();
            p.WaitForExit();
            if (p.ExitCode != 0) throw new InvalidDataException(L.T("Arşiv açılamadı: {0}", err));
        }
        if (!File.Exists(Path.Combine(tmp, "OptiScaler.dll"))) throw new InvalidDataException(L.T("Arşivde OptiScaler.dll yok."));
        Directory.Move(tmp, target);
    }
}
