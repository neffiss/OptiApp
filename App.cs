using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using Microsoft.Win32;

[assembly: AssemblyTitle("OptiApp")]
[assembly: AssemblyProduct("OptiApp")]
[assembly: AssemblyVersion("1.0.0.0")]
[assembly: AssemblyInformationalVersion("1.0.0")] // must match the release tag

class App
{
    static readonly string Data = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "OptiApp");
    static readonly string ManualList = Path.Combine(Data, "games.txt");
    static readonly string LanguageFile = Path.Combine(Data, "language.txt");
    static readonly string MenuKeyFile = Path.Combine(Data, "menukey.txt");

    // What each file name is in Windows, and when to pick it. Same order as Installer.DllNames.
    static readonly string[] DllHelp =
    {
        "Windows'un DirectX görüntü katmanı. DirectX 10, 11 ve 12 oyunlarının neredeyse hepsi yükler.\nNe zaman: İlk bunu dene. ReShade de bu adı kullanıyorsa başka bir ad seç.",
        "Windows'un ses ve zamanlayıcı kitaplığı. Grafik teknolojisinden bağımsızdır, birçok oyun yükler.\nNe zaman: Vulkan oyunlarında ve Xbox / Microsoft Store oyunlarında.",
        "Dosyaların sürüm bilgisini okuyan küçük bir Windows kitaplığı.\nNe zaman: Xbox / Microsoft Store oyunlarında ya da dxgi.dll başka bir moda aitse.",
        "Windows'un hata ayıklama kitaplığı. Çökme raporu hazırlayan oyunlar yükler.\nNe zaman: dxgi, winmm ve version işe yaramadıysa.",
        "DirectX 12'nin kendisi. Yalnızca DirectX 12 oyunları yükler.\nNe zaman: DirectX 12 oyununda DLSS çöküyorsa. DirectX 11 ve Vulkan oyunlarında seçme.",
        "Windows'un internet kitaplığı. Çevrimiçi servislere bağlanan bazı oyunlar yükler.\nNe zaman: Yedek seçenek, daha yaygın adlar işe yaramadıysa.",
        "Windows'un web istekleri (HTTP) kitaplığı. Sunucuyla konuşan bazı oyunlar yükler.\nNe zaman: Yedek seçenek, wininet.dll de işe yaramadıysa."
    };

    readonly Window window;
    readonly ListBox games, dllName;
    readonly Button menuKeyButton;
    int menuKey;
    bool choosingKey;
    readonly TextBlock status;
    readonly ProgressBar progress;
    bool busy;
    Game shown;
    Dictionary<string, List<string>> antiCheatList; // null when unavailable
    bool updateCheckFailed;
    TaskCompletionSource<bool> answer;
    readonly List<Action> fixedTexts = new List<Action>(); // each re-applies one text from Window.xaml

    [DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);

    T Get<T>(string name) where T : class { return (T)window.FindName(name); }
    Game Selected { get { return (Game)games.SelectedItem; } }

    [STAThread]
    static void Main() { new Application().Run(new App().window); }

    App()
    {
        using (var xaml = Assembly.GetExecutingAssembly().GetManifestResourceStream("Window.xaml"))
            window = (Window)XamlReader.Load(xaml);
        games = Get<ListBox>("Games");
        dllName = Get<ListBox>("DllName");
        status = Get<TextBlock>("Status");
        progress = Get<ProgressBar>("Progress");
        dllName.ItemsSource = Installer.DllNames;
        menuKey = Installer.ParseKey(File.Exists(MenuKeyFile) ? File.ReadAllText(MenuKeyFile) : "");
        menuKeyButton = Get<Button>("MenuKey");
        menuKeyButton.Click += (s, e) =>
        {
            choosingKey = true;
            menuKeyButton.Focus();
            ShowMenuKey();
            status.Text = L.T("Menüyü açacak tuşa bas. Vazgeçmek için Esc'ye bas.");
        };
        menuKeyButton.PreviewKeyDown += ChooseKey;
        menuKeyButton.LostKeyboardFocus += (s, e) => StopChoosingKey();

        L.English = File.Exists(LanguageFile) ? File.ReadAllText(LanguageFile) == "en"
            : System.Globalization.CultureInfo.CurrentUICulture.TwoLetterISOLanguageName != "tr";
        CollectTexts(window);
        fixedTexts.ForEach(apply => apply());
        ShowMenuKey();
        var language = Get<ListBox>("Language");
        language.SelectedIndex = L.English ? 1 : 0;
        language.SelectionChanged += (s, e) => SetLanguage(language.SelectedIndex == 1);

        dllName.SelectionChanged += (s, e) => ShowDllInfo();
        games.SelectionChanged += (s, e) => ShowDetails();
        Get<Button>("AddGame").Click += (s, e) => AddGame();
        Get<Button>("ChangeExe").Click += (s, e) => ChangeExe();
        Get<Button>("OpenFolder").Click += (s, e) => Process.Start("explorer.exe", "\"" + Selected.Dir + "\"");
        Get<Button>("Install").Click += (s, e) => Install();
        Get<Button>("UpdateAll").Click += (s, e) => UpdateAll();
        Get<Button>("Remove").Click += (s, e) => Remove();
        Get<Button>("DialogYes").Click += (s, e) => answer.TrySetResult(true);
        Get<Button>("DialogNo").Click += (s, e) => answer.TrySetResult(false);
        window.SourceInitialized += (s, e) =>
        {
            var hwnd = new WindowInteropHelper(window).Handle;
            int dark = 1, caption = 0x001B1614; // BGR; older Windows versions ignore both calls
            DwmSetWindowAttribute(hwnd, 20, ref dark, 4);
            DwmSetWindowAttribute(hwnd, 35, ref caption, 4);
        };
        window.Closing += (s, e) => { if (busy && answer == null) { e.Cancel = true; status.Text = L.T("İşlem sürüyor, bitince kapatabilirsin."); } };
        window.Loaded += (s, e) => Rescan();
        Get<Button>("Refresh").Click += (s, e) => Rescan();
    }

    void Rescan()
    {
        var selected = Selected == null ? null : Selected.Exe;
        Run(L.T("Oyunlar aranıyor…"), async () =>
        {
            var found = await Task.Run(() =>
            {
                var listed = Task.Run(() => AntiCheatList.Load(Path.Combine(Data, "anticheat.json")));
                var list = Scanner.ScanAll(ManualList);
                foreach (var g in list) g.Thumb = Thumb(g);
                antiCheatList = listed.Result;
                if (antiCheatList != null) foreach (var g in list) Scanner.AddListed(g, antiCheatList);
                return list;
            });
            games.ItemsSource = found;
            RefreshGames();
            games.SelectedItem = found.FirstOrDefault(g => g.Exe == selected) ?? games.Items.Cast<Game>().FirstOrDefault();
            if (Selected != null) games.ScrollIntoView(Selected);
            return CountText();
        });
        CheckForUpdate();
    }

    /// Runs beside the game scan, so a slow connection never delays the list.
    async void CheckForUpdate()
    {
        updateCheckFailed = false;
        try { await Task.Run(() => Package.ReadRelease()); }
        catch (Exception) { updateCheckFailed = true; } // reported in the footer; installing shows the actual error
        if (busy) return; // Run refreshes when it ends
        RefreshGames();
        ShowDetails();
    }

    void ShowUpdates()
    {
        var outdated = games.Items.Cast<Game>().Count(g => g.Outdated);
        Show("UpdateAll", outdated > 0);
        Get<Button>("UpdateAll").Content = L.T("{0} oyunu {1} sürümüne güncelle", outdated, Package.Latest);
        Get<TextBlock>("LatestInfo").Text = Package.Latest != null ? L.T("Son OptiScaler sürümü: {0}", Package.Latest)
            : updateCheckFailed ? L.T("Yeni sürüm kontrol edilemedi") : "";
    }

    /// Items.Refresh() alone keeps the old group headers, so the grouping is rebuilt too.
    void RefreshGames()
    {
        games.Items.SortDescriptions.Clear();
        games.Items.SortDescriptions.Add(new SortDescription("Rank", ListSortDirection.Ascending));
        games.Items.SortDescriptions.Add(new SortDescription("Name", ListSortDirection.Ascending));
        games.Items.GroupDescriptions.Clear();
        games.Items.GroupDescriptions.Add(new System.Windows.Data.PropertyGroupDescription("Group"));
        games.Items.Refresh();
        ShowUpdates();
    }

    string CountText()
    {
        var count = games.Items.Count;
        return count > 0 ? L.T("{0} oyun bulundu.", count) : L.T("Oyun bulunamadı. Soldaki düğmeyle oyunun .exe dosyasını ekleyebilirsin.");
    }

    void CollectTexts(DependencyObject parent)
    {
        foreach (var child in LogicalTreeHelper.GetChildren(parent).OfType<FrameworkElement>())
        {
            var element = child;
            var text = element as TextBlock;
            var button = element as Button;
            var label = System.Windows.Automation.AutomationProperties.GetName(element);
            if (text != null && L.En.ContainsKey(text.Text)) { var key = text.Text; fixedTexts.Add(() => text.Text = L.T(key)); }
            if (button != null && button.Content is string) { var key = (string)button.Content; fixedTexts.Add(() => button.Content = L.T(key)); }
            if (L.En.ContainsKey(label)) fixedTexts.Add(() => System.Windows.Automation.AutomationProperties.SetName(element, L.T(label)));
            CollectTexts(element);
        }
    }

    void SetLanguage(bool english)
    {
        L.English = english;
        Save(LanguageFile, english ? "en" : "tr");
        fixedTexts.ForEach(apply => apply());
        ShowMenuKey();
        RefreshGames();
        ShowDetails();
        ShowDllInfo();
        status.Text = CountText();
    }

    static void Save(string file, string text)
    {
        try
        {
            Directory.CreateDirectory(Data);
            File.WriteAllText(file, text);
        }
        catch (IOException) { } // the choice still works, it just isn't remembered
    }

    [DllImport("user32.dll")]
    static extern uint MapVirtualKey(uint code, uint mapType);

    /// What is printed on the key in the user's keyboard layout, or the key's English name.
    static string KeyName(int code)
    {
        var letter = (char)(MapVirtualKey((uint)code, 2) & 0x7FFF); // the top bit marks accent keys
        var isNumpad = code >= 0x60 && code <= 0x6F;
        if (letter > ' ' && !isNumpad) return char.ToUpper(letter).ToString();
        switch (code)
        {
            case 0x08: return "Backspace";
            case 0x0D: return "Enter";
            case 0x14: return "Caps Lock";
            default: return KeyInterop.KeyFromVirtualKey(code).ToString();
        }
    }

    void ShowMenuKey()
    {
        menuKeyButton.Content = choosingKey ? L.T("Bir tuşa bas…") : L.T("{0} (değiştir)", KeyName(menuKey));
    }

    void StopChoosingKey()
    {
        if (!choosingKey) return;
        choosingKey = false;
        ShowMenuKey();
        status.Text = CountText();
    }

    void ChooseKey(object sender, KeyEventArgs e)
    {
        if (!choosingKey) return;
        e.Handled = true;
        if (e.IsRepeat) return; // the Enter that pressed the button may still be held down
        var key = e.Key == Key.System ? e.SystemKey : e.Key == Key.DeadCharProcessed ? e.DeadCharProcessedKey : e.Key == Key.ImeProcessed ? e.ImeProcessedKey : e.Key;
        if (key == Key.Escape) { StopChoosingKey(); return; }
        var code = KeyInterop.VirtualKeyFromKey(key);
        if (code == 0 || (key >= Key.LeftShift && key <= Key.RightAlt) || key == Key.LWin || key == Key.RWin) return; // keep waiting
        if (key == Key.End || key == Key.PageUp || key == Key.PageDown)
        {
            status.Text = L.T("{0} tuşunu OptiScaler başka bir iş için kullanıyor. Başka bir tuşa bas.", KeyName(code));
            return;
        }
        choosingKey = false;
        SetMenuKey(code);
        ShowMenuKey();
    }

    /// The key belongs to the keyboard, not to one game, so it applies to every installed game and to later installs.
    void SetMenuKey(int key)
    {
        menuKey = key;
        Save(MenuKeyFile, "0x" + key.ToString("X2"));
        Run(L.T("Menü tuşu ayarlanıyor…"), async () =>
        {
            var dirs = games.Items.Cast<Game>().Where(g => g.Installed != null).Select(g => g.Dir).ToList();
            await Task.Run(() => dirs.ForEach(dir => Installer.SetMenuKey(dir, key)));
            return L.T("Menü tuşu: {0}. Oyun açıksa yeniden başlat.", KeyName(key));
        });
    }

    void ShowDllInfo()
    {
        Get<TextBlock>("DllInfo").Text = dllName.SelectedIndex < 0 ? "" : L.T(DllHelp[dllName.SelectedIndex]);
    }

    async void Run(string text, Func<Task<string>> work)
    {
        if (busy) return;
        busy = true;
        Get<UIElement>("Main").IsEnabled = false;
        status.Text = text;
        string error = null;
        try { status.Text = await work(); }
        catch (UnauthorizedAccessException) { error = L.T("Dosyalara yazılamadı. Oyun açıksa kapat. Sorun sürerse OptiApp'i yönetici olarak çalıştır."); }
        catch (Exception e) { error = e.Message; }
        progress.Visibility = Visibility.Hidden;
        if (error != null)
        {
            status.Text = L.T("İşlem tamamlanamadı");
            await Ask(L.T("İşlem tamamlanamadı"), error, L.T("Tamam"), null);
        }
        busy = false;
        Get<UIElement>("Main").IsEnabled = true;
        RefreshGames();
        ShowDetails();
    }

    /// In-app dialog. Only called while Main is disabled; without a "no" label it is a plain notice.
    async Task<bool> Ask(string title, string message, string yes, string no)
    {
        Get<TextBlock>("DialogTitle").Text = title;
        Get<TextBlock>("DialogText").Text = message;
        Button yesButton = Get<Button>("DialogYes"), noButton = Get<Button>("DialogNo");
        yesButton.Content = yes;
        yesButton.IsCancel = no == null;
        noButton.Content = no;
        noButton.IsCancel = no != null;
        noButton.Visibility = no == null ? Visibility.Collapsed : Visibility.Visible;
        answer = new TaskCompletionSource<bool>();
        Get<UIElement>("Dialog").Visibility = Visibility.Visible;
        window.UpdateLayout();
        (no == null ? yesButton : noButton).Focus();
        var result = await answer.Task;
        answer = null;
        Get<UIElement>("Dialog").Visibility = Visibility.Collapsed;
        return result;
    }

    static BitmapSource LoadImage(string file, int width)
    {
        if (file == null) return null;
        try
        {
            var image = new BitmapImage();
            image.BeginInit();
            image.CacheOption = BitmapCacheOption.OnLoad;
            image.DecodePixelWidth = width;
            image.UriSource = new Uri(file);
            image.EndInit();
            image.Freeze();
            return image;
        }
        catch (Exception) { return null; } // artwork is decoration; a damaged file must not stop the app
    }

    static BitmapSource Thumb(Game g)
    {
        var cover = LoadImage(g.CoverFile, 88);
        if (cover != null) return cover;
        try
        {
            using (var icon = System.Drawing.Icon.ExtractAssociatedIcon(g.Exe))
            {
                var image = Imaging.CreateBitmapSourceFromHIcon(icon.Handle, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions());
                image.Freeze();
                return image;
            }
        }
        catch (Exception) { return null; }
    }

    void ShowHero(Game g)
    {
        if (g == shown) return;
        shown = g;
        var hero = Get<Image>("Hero");
        hero.Source = LoadImage(g.HeroFile, 1600);
        if (SystemParameters.ClientAreaAnimation)
            hero.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(220)));
    }

    void Show(string name, bool visible)
    {
        Get<UIElement>(name).Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
    }

    void Chip(string tech, bool found)
    {
        var chip = Get<TextBlock>("Has" + tech);
        chip.Text = (found ? "✓ " : "") + tech;
        ((Border)chip.Parent).Opacity = found ? 1 : 0.55;
        ((Border)chip.Parent).ToolTip = found ? L.T("{0} dosyası oyunda bulundu", tech) : L.T("{0} dosyası bulunamadı", tech);
    }

    void ShowDetails()
    {
        var g = Selected;
        Get<UIElement>("Details").Visibility = g == null ? Visibility.Hidden : Visibility.Visible;
        if (g == null) return;
        var installed = g.Installed;
        var changed = g != shown;
        ShowHero(g);
        foreach (var tech in new[] { "DLSS", "FSR", "XeSS" }) Chip(tech, g.Upscalers.Contains(tech));
        Chip("FG", g.FrameGen.Count > 0);
        Get<TextBlock>("GameName").Text = g.Name;
        Get<TextBlock>("Support").Text = g.Outdated
            ? L.T("OptiScaler {0} kurulu, yeni sürüm {1} çıktı. Güncellerken ayarların korunur.", installed, Package.Latest)
            : installed != null
            ? L.T("OptiScaler {0} kurulu. Oyunda {1} tuşuyla menüyü aç.", installed, KeyName(Installer.MenuKey(g.Dir)))
            : L.T("Oyunda bulunan: {0}. OptiScaler kurulabilir.", string.Join(", ", g.Upscalers.Concat(g.FrameGen)));
        var supported = g.Upscalers.Count > 0;
        Show("Support", installed != null || supported);
        Show("NoSupport", !supported);
        Show("NoFrameGen", supported && g.FrameGen.Count == 0);
        Show("AntiCheat", g.AntiCheat);
        Show("NoAntiCheat", !g.AntiCheat);
        Get<TextBlock>("AntiCheatTitle").Text = L.T("Hile koruması var: {0}", g.AntiCheatNames);
        Get<TextBlock>("NoAntiCheat").Text = antiCheatList != null
            ? L.T("Hile koruması bulunamadı. Yine de online oynuyorsan dikkatli ol, her koruma tespit edilemeyebilir.")
            : L.T("Oyun dosyalarında hile koruması bulunamadı. Çevrimiçi liste alınamadığı için VAC gibi korumalar kontrol edilemedi.");
        Get<TextBlock>("ExePath").Text = g.Exe;
        Get<Button>("ChangeExe").IsEnabled = installed == null;
        Get<Button>("Install").Content = g.Outdated ? L.T("{0} sürümüne güncelle", Package.Latest) : installed != null ? L.T("Yeniden kur") : supported ? L.T("OptiScaler'ı kur") : L.T("Yine de kur");
        Get<Button>("Install").Style = (Style)window.FindResource(supported || installed != null ? "Primary" : "Secondary");
        Get<Button>("Remove").Visibility = installed != null ? Visibility.Visible : Visibility.Collapsed;
        if (installed != null) dllName.SelectedItem = Installer.InstalledDll(g.Dir);
        else if (changed) dllName.SelectedItem = Installer.DllNames[0];
    }

    string PickExe(string startDir)
    {
        var dialog = new OpenFileDialog { Title = L.T("Oyunun .exe dosyasını seç"), Filter = L.T("Oyun") + " (*.exe)|*.exe", InitialDirectory = startDir };
        return dialog.ShowDialog(window) == true ? dialog.FileName : null;
    }

    void AddGame()
    {
        var exe = PickExe(null);
        if (exe == null) return;
        Run(L.T("Oyun inceleniyor…"), async () =>
        {
            var list = (List<Game>)games.ItemsSource;
            var game = list.FirstOrDefault(g => g.Exe.Equals(exe, StringComparison.OrdinalIgnoreCase));
            if (game == null)
            {
                game = await Task.Run(() => Scanner.Inspect(Path.GetFileNameWithoutExtension(exe), Path.GetDirectoryName(exe), exe));
                game.Thumb = Thumb(game);
                if (antiCheatList != null) Scanner.AddListed(game, antiCheatList);
                Directory.CreateDirectory(Data);
                File.AppendAllLines(ManualList, new[] { exe });
                list.Insert(0, game);
                RefreshGames();
            }
            games.SelectedItem = game;
            return L.T("{0} eklendi.", game.Name);
        });
    }

    void ChangeExe()
    {
        var exe = PickExe(Selected.Dir);
        if (exe == null) return;
        Selected.Exe = exe;
        RefreshGames();
        ShowDetails();
    }

    void Install()
    {
        var g = Selected;
        var dll = (string)dllName.SelectedItem;
        var key = menuKey;
        Run(L.T("OptiScaler'ın son sürümü alınıyor…"), async () =>
        {
            if (!Installer.IsX64(g.Exe)) throw new InvalidOperationException(L.T("Bu dosya 64 bit bir oyun değil. OptiScaler yalnızca 64 bit oyunlarda çalışır."));
            var foreign = Installer.ForeignInstall(g.Dir);
            if (foreign != null) throw new InvalidOperationException(L.T("Bu klasörde elle kurulmuş bir OptiScaler var ({0}). Önce klasördeki Remove_OptiScaler.bat ile onu kaldır.", foreign));
            if (g.Installed == null && g.AntiCheat && !await Ask(L.T("Hile koruması var: {0}", g.AntiCheatNames), L.T("OptiScaler hesabının banlanmasına yol açabilir."), L.T("Yine de kur"), L.T("Vazgeç"))) return L.T("Kurulum iptal edildi.");
            if (g.Installed == null && File.Exists(Path.Combine(g.Dir, dll))
                && !await Ask(L.T("Klasörde zaten {0} var", dll), L.T("ReShade gibi başka bir moda ait olabilir. OptiScaler kuruluyken o dosya devre dışı kalır, kaldırınca geri gelir."), L.T("Devam et"), L.T("Vazgeç"))) return L.T("Kurulum iptal edildi.");

            var package = await GetPackage();
            var version = Path.GetFileName(package);
            status.Text = L.T("Kuruluyor…");
            var isNew = g.Installed == null; // an existing install keeps its own settings
            await Task.Run(() =>
            {
                Installer.Install(package, version, g.Dir, dll);
                if (isNew) Installer.SetMenuKey(g.Dir, key);
            });
            return L.T("{0}: OptiScaler {1} kuruldu. Oyunda {2} tuşuna bas.", g.Name, version, KeyName(Installer.MenuKey(g.Dir)));
        });
    }

    Task<string> GetPackage()
    {
        progress.Value = 0;
        progress.Visibility = Visibility.Visible;
        return Package.GetLatest(Path.Combine(Data, "packages"), p => window.Dispatcher.BeginInvoke((Action)(() => progress.Value = p)));
    }

    void UpdateAll()
    {
        Run(L.T("OptiScaler'ın son sürümü alınıyor…"), async () =>
        {
            var package = await GetPackage();
            var version = Path.GetFileName(package);
            var failed = new List<string>();
            var outdated = games.Items.Cast<Game>().Where(g => g.Outdated).ToList();
            foreach (var game in outdated)
            {
                var g = game;
                status.Text = L.T("{0} güncelleniyor…", g.Name);
                try { await Task.Run(() => Installer.Install(package, version, g.Dir, Installer.InstalledDll(g.Dir))); }
                catch (Exception e) { failed.Add(g.Name + ": " + e.Message); } // one locked game must not stop the others
            }
            if (failed.Count > 0) throw new InvalidOperationException(L.T("Bazı oyunlar güncellenemedi:") + "\n\n" + string.Join("\n", failed));
            return L.T("{0} oyun OptiScaler {1} sürümüne güncellendi.", outdated.Count, version);
        });
    }

    void Remove()
    {
        var g = Selected;
        Run(L.T("Onay bekleniyor…"), async () =>
        {
            if (!await Ask(L.T("OptiScaler kaldırılsın mı?"), L.T("OptiScaler ve bu oyundaki ayarları silinir. Oyunun orijinal dosyaları geri yüklenir."), L.T("Kaldır"), L.T("Vazgeç"))) return L.T("Kaldırma iptal edildi.");
            status.Text = L.T("Kaldırılıyor…");
            await Task.Run(() =>
            {
                Installer.EnsureNotInUse(g.Dir);
                Installer.Uninstall(g.Dir, false);
            });
            return L.T("{0}: OptiScaler kaldırıldı.", g.Name);
        });
    }
}
