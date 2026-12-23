using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

static class Test
{
    static void Check(bool ok, string what)
    {
        if (!ok) throw new Exception("FAIL: " + what);
        Console.WriteLine("ok   " + what);
    }

    static void Put(string path, string text)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        File.WriteAllText(path, text);
    }

    static string Snapshot(string dir)
    {
        return string.Join("\n", Directory.GetFileSystemEntries(dir, "*", SearchOption.AllDirectories).OrderBy(x => x)
            .Select(x => x + "=" + (File.Exists(x) ? File.ReadAllText(x) : "<dir>")));
    }

    // Runs from the project folder: every interface text in the sources needs an English entry.
    static void CheckTranslations()
    {
        var used = new[] { "App.cs", "Core.cs" }.SelectMany(File.ReadAllLines).Where(l => !l.TrimStart().StartsWith("//"))
            .SelectMany(l => Regex.Matches(l, @"(L\.T\()?""((?:[^""\\]|\\.)*)""").Cast<Match>())
            .Where(m => m.Groups[1].Success || Regex.IsMatch(m.Groups[2].Value, "[ğüşöçıİĞÜŞÖÇ]")).Select(m => m.Groups[2].Value.Replace("\\n", "\n"))
            .Concat(Regex.Matches(File.ReadAllText("Window.xaml"), @"\b(Text|Content|AutomationProperties\.Name)=""([^""{]+)""").Cast<Match>()
                .Select(m => m.Groups[2].Value).Except(new[] { "⚠", "TR", "EN", "Türkçe", "English" })).Distinct().ToList();
        var missing = used.Where(u => !L.En.ContainsKey(u)).Concat(L.En.Keys.Except(used).Select(k => "unused: " + k)).ToList();
        Check(used.Count > 50 && missing.Count == 0, "every text is translated " + string.Join(" / ", missing));
        Func<string, string> holes = s => string.Join("", Regex.Matches(s, @"\{\d\}").Cast<Match>().Select(m => m.Value).OrderBy(v => v));
        Check(L.En.All(p => holes(p.Key) == holes(p.Value)), "translations keep their placeholders");
        L.English = true;
        Check(L.T("{0} eklendi.", "X") == "X added.", "switches language");
        L.English = false;
    }

    static int Main()
    {
        var t = Path.Combine(Path.GetTempPath(), "optiapp-test-" + Guid.NewGuid().ToString("N"));
        try
        {
            CheckTranslations();
            var src = t + @"\src"; var pkg = t + @"\v1"; var root = t + @"\game"; var bin = root + @"\Proj\Binaries\Win64";
            Put(src + @"\OptiScaler.dll", "opti"); Put(src + @"\OptiScaler.ini", "Dxgi=auto");
            Put(src + @"\amd_fidelityfx_dx12.dll", "opti-ffx"); Put(src + @"\D3D12_Optiscaler\D3D12Core.dll", "core");
            Put(src + @"\setup_windows.bat", "x"); Put(src + @"\!! README.txt", "x");
            var tar = Process.Start(new ProcessStartInfo(Environment.SystemDirectory + @"\tar.exe", "-a -cf \"" + t + "\\p.7z\" -C \"" + src + "\" .") { UseShellExecute = false });
            tar.WaitForExit();
            Package.Extract(t + @"\p.7z", pkg);
            Check(File.ReadAllText(pkg + @"\D3D12_Optiscaler\D3D12Core.dll") == "core", "7z extraction");

            Put(root + @"\Launcher.exe", new string('x', 999)); Put(root + @"\Boot.exe", new string('x', 500));
            Put(root + @"\Engine\Tool.exe", new string('x', 999)); Put(bin + @"\Proj-Win64-Shipping.exe", "x");
            Put(root + @"\Engine\Plugins\nvngx_dlss.dll", "dlss"); Put(bin + @"\amd_fidelityfx_dx12.dll", "game-ffx");
            Put(bin + @"\dxgi.dll", "reshade");
            var g = Scanner.Inspect("Proj", root, null);
            Check(g.Exe == bin + @"\Proj-Win64-Shipping.exe", "picks the Unreal shipping exe");
            Check(g.Upscalers.Contains("DLSS") && g.Upscalers.Contains("FSR") && !g.AntiCheat, "detects upscalers");
            Check(!Installer.IsX64(g.Exe) && Installer.IsX64(Environment.SystemDirectory + @"\cmd.exe"), "x64 check");

            var ac = t + @"\ac";
            Put(ac + @"\Game.exe", "x"); Put(ac + @"\anticheat-notes.txt", "x"); Put(ac + @"\surface-base.dll", "x");
            Put(ac + @"\nvngx_dlssg.dll", "x"); Put(ac + @"\libxess_fg.dll", "x");
            var clean = Scanner.Inspect("Garry's Mod", ac, null);
            Check(!clean.AntiCheat, "no false anti-cheat alarm");
            Check(clean.FrameGen.Count == 2 && clean.Upscalers.Count == 0, "frame generation is separate from upscaling");
            var listed = AntiCheatList.Parse("[{\"name\":\"Garrys Mod\",\"anticheats\":[\"VAC\"],\"storeIds\":{\"steam\":\"4000\"}},{\"name\":\"Empty\",\"anticheats\":[],\"storeIds\":{}},{\"name\":\"NoIds\",\"anticheats\":[\"X\"]}]");
            Scanner.AddListed(clean, listed);
            Check(clean.AntiCheats.Single() == "VAC", "listed anti-cheat by name");
            var byId = new Game { Name = "Other", SteamId = "4000" };
            Scanner.AddListed(byId, listed);
            Check(byId.AntiCheats.Single() == "VAC", "listed anti-cheat by Steam id");
            foreach (var f in new[] { "EasyAntiCheat_EOS_Setup.exe", "BEService_x64.exe", "GameMon.des", "x3.xem", "ACE-Base.sys", "EAAntiCheat.GameServiceLauncher.exe", "MyAntiCheat.dll" }) Put(ac + "\\AC\\" + f, "x");
            Check(string.Join("|", Scanner.Inspect("G", ac, null).AntiCheats.OrderBy(x => x, StringComparer.Ordinal))
                == "Anti-Cheat Expert|BattlEye|EA anticheat|Easy Anti-Cheat|Unknown (Custom)|XIGNCODE3|nProtect GameGuard", "names each anti-cheat");

            var before = Snapshot(root);
            Installer.Install(pkg, "v1", bin, "dxgi.dll");
            Check(File.ReadAllText(bin + @"\dxgi.dll") == "opti" && !File.Exists(bin + @"\OptiScaler.dll"), "dll renamed");
            Check(!File.Exists(bin + @"\setup_windows.bat") && Installer.InstalledVersion(bin) == "v1", "installed");
            File.WriteAllText(bin + @"\OptiScaler.log", "log");
            Installer.Uninstall(bin, false);
            Check(Snapshot(root) == before, "uninstall restores the game exactly");

            Installer.Install(pkg, "v1", bin, "dxgi.dll");
            File.WriteAllText(bin + @"\OptiScaler.ini", "Dxgi=false");
            Installer.Install(pkg, "v2", bin, "winmm.dll");
            Check(File.ReadAllText(bin + @"\OptiScaler.ini") == "Dxgi=false", "update keeps user settings");
            Check(File.ReadAllText(bin + @"\dxgi.dll") == "reshade" && File.ReadAllText(bin + @"\winmm.dll") == "opti", "switching the dll name");
            Installer.Uninstall(bin, false);
            Check(Snapshot(root) == before, "uninstall after update restores the game exactly");

            Installer.Install(pkg, "v1", bin, "winmm.dll");
            File.WriteAllText(bin + @"\OptiScaler.ini", "Dxgi=false");
            var game = new Game { Exe = bin + @"\Proj-Win64-Shipping.exe" };
            Check(!game.Outdated, "no update notice before the version check");
            Package.Latest = "v2";
            Check(game.Outdated && game.Badge == "OptiScaler v1 → v2", "notices a newer version");
            Check(Installer.InstalledDll(bin) == "winmm.dll", "remembers the installed file name");
            var installedState = Snapshot(root);
            using (File.Open(bin + @"\winmm.dll", FileMode.Open, FileAccess.Read, FileShare.Read))
            {
                var inUse = false;
                try { Installer.Install(pkg, "v2", bin, "winmm.dll"); } catch (InvalidOperationException) { inUse = true; }
                Check(inUse, "update refuses while the game runs");
            }
            Check(Snapshot(root) == installedState, "refused update leaves the old version intact");
            Installer.Install(pkg, "v2", bin, Installer.InstalledDll(bin));
            Check(!game.Outdated && File.ReadAllText(bin + @"\OptiScaler.ini") == "Dxgi=false", "update clears the notice and keeps settings");
            Installer.Uninstall(bin, false);
            Check(Snapshot(root) == before, "uninstall after an update restores the game exactly");
            Directory.CreateDirectory(t + @"\cache\v1"); Directory.CreateDirectory(t + @"\cache\v3.partial");
            Check(Package.Cached(t + @"\cache") == null, "offline: an older package is not passed off as the latest");
            Package.Latest = null;
            Check(Package.Cached(t + @"\cache") == t + @"\cache\v1", "offline: falls back to the downloaded package");

            var key = t + @"\key";
            Put(key + @"\OptiScaler.ini", "[Menu]\r\n; ShortcutKey=0x08\r\nShortcutKey=auto\r\nFGShortcutKey=auto\r\n");
            Check(Installer.MenuKey(key) == 0x2D, "default menu key");
            Installer.SetMenuKey(key, 0x77);
            Check(Installer.MenuKey(key) == 0x77 && File.ReadAllText(key + @"\OptiScaler.ini")
                == "[Menu]\r\n; ShortcutKey=0x08\r\nShortcutKey=0x77\r\nFGShortcutKey=auto\r\n", "menu key changes only its own line");
            Check(Installer.ParseKey("0x0D") == 13 && Installer.ParseKey("119") == 119 && new[] { "", "-1", "0x", "F8", "0xFFFF" }.All(x => Installer.ParseKey(x) == 0x2D), "reads key codes");

            using (File.Open(bin + @"\dxgi.dll", FileMode.Open, FileAccess.Read, FileShare.Read))
            {
                var failed = false;
                try { Installer.Install(pkg, "v1", bin, "dxgi.dll"); } catch (IOException) { failed = true; }
                Check(failed, "locked file reports an error");
            }
            Check(Snapshot(root) == before, "failed install rolls back");

            Installer.Install(pkg, "v1", bin, "dxgi.dll");
            File.WriteAllText(bin + @"\amd_fidelityfx_dx12.dll", "game-ffx-new");
            Installer.Uninstall(bin, false);
            Check(File.ReadAllText(bin + @"\amd_fidelityfx_dx12.dll") == "game-ffx-new", "keeps a file the game updated");

            Put(bin + "\\" + Installer.ManifestName, "v1\nC\t\t..\\..\\..\\Boot.exe\n");
            var refused = false;
            try { Installer.Uninstall(bin, false); } catch (InvalidDataException) { refused = true; }
            Check(refused && File.Exists(root + @"\Boot.exe"), "refuses paths outside the game folder");
            Console.WriteLine("ALL OK");
            return 0;
        }
        catch (Exception e) { Console.WriteLine(e); return 1; }
        finally { if (Directory.Exists(t)) Directory.Delete(t, true); }
    }
}
