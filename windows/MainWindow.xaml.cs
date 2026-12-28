using System.Diagnostics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Uklid;

public sealed partial class MainWindow : Window
{
    readonly HashSet<Candidate> selected = new();
    readonly Dictionary<Candidate, (CheckBox Box, StackPanel Card)> checks = new();
    readonly DispatcherTimer timer = new() { Interval = TimeSpan.FromMilliseconds(400) };
    readonly IntPtr handle;
    string folder = "";
    bool busy;
    ulong? lowSpace;
    bool movedToTrash;
    int tipIndex;
    const string generalTip = "Jednou měsíčně projděte stažené archivy a instalátory.";
    readonly string[] tips = [
        generalTip,
        "V chatech omezte automatické stahování videí a příloh.",
        "U zálohovaných souborů v cloudu zvažte režim jen online.",
        "Po rozbalení archivu zkontrolujte, zda potřebujete obě kopie."
    ];
    Audit audit = new("");

    bool cleanupPage, expanded;
    static readonly string appearanceFile = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Uklid", "appearance.txt");

    public MainWindow()
    {
        InitializeComponent();
        handle = WindowNative.GetWindowHandle(this);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "art", "AppIcon.ico"));
        AppWindow.Resize(new Windows.Graphics.SizeInt32 { Width = 1180, Height = 860 });
        timer.Tick += (_, _) => Progress.Text = $"Procházím soubory…  {Engine.uklid_progress():N0}";
        Root.SizeChanged += (_, _) => ArrangePanels();
        GuidanceFooter.SizeChanged += (_, args) => AppearanceFooter.MinHeight = args.NewSize.Height;
        AppearanceFooter.SizeChanged += (_, args) => GuidanceRow.MinHeight = args.NewSize.Height;
        Results.SizeChanged += (_, args) => {
            if (args.NewSize.Width != args.PreviousSize.Width) ArrangeCards();
        };
        Search.TextChanged += (_, _) => FilterChoices();
        SelectedOnly.Click += (_, _) => FilterChoices();
        var shortcut = new Microsoft.UI.Xaml.Input.KeyboardAccelerator {
            Key = Windows.System.VirtualKey.F, Modifiers = Windows.System.VirtualKeyModifiers.Control
        };
        shortcut.Invoked += (_, args) => {
            if (!Search.IsEnabled) return;
            Search.Focus(FocusState.Keyboard);
            Search.SelectAll();
            args.Handled = true;
        };
        Root.KeyboardAccelerators.Add(shortcut);
        try
        {
            if (File.Exists(appearanceFile))
                Root.RequestedTheme = File.ReadAllText(appearanceFile) switch {
                    "Light" => ElementTheme.Light, "Dark" => ElementTheme.Dark, _ => ElementTheme.Default
                };
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            Root.RequestedTheme = ElementTheme.Default;
        }
        Appearance.SelectedIndex = (int)Root.RequestedTheme;
        Appearance.SelectionChanged += (_, _) => {
            if (Appearance.SelectedIndex < 0) return;
            Root.RequestedTheme = (ElementTheme)Appearance.SelectedIndex;
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(appearanceFile)!);
                File.WriteAllText(appearanceFile, Root.RequestedTheme.ToString());
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException)
            {
                Message.Text = "Nastavení vzhledu se nepodařilo uložit. Platí pro toto spuštění.";
            }
        };
    }

    static Style GetStyle(string name) => (Style)Application.Current.Resources[name];

    void ArrangePanels()
    {
        bool narrow = Root.ActualWidth < 880;
        bool compact = Root.ActualWidth < 640;
        bool tiny = Root.ActualWidth < 480;
        Shell.DisplayMode = narrow ? SplitViewDisplayMode.Overlay : SplitViewDisplayMode.Inline;
        Shell.IsPaneOpen = !narrow;
        MenuButton.Visibility = Show(narrow);
        Grid.SetRow(Actions, compact ? 1 : 0);
        Grid.SetColumn(Actions, compact ? 0 : 1);
        Grid.SetColumnSpan(Actions, compact ? 2 : 1);
        Home.Content = tiny ? "Výchozí" : "Výchozí sken";
        ChooseFolder.Content = tiny ? "Složka" : "Vybrat složku";
        Rescan.Content = tiny ? "Sken" : "Nový sken";
        Grid.SetRow(ResetSelection, tiny ? 1 : 0);
        Grid.SetRow(Review, tiny ? 1 : 0);
        Grid.SetColumnSpan(SelectionTotal, tiny ? 3 : 1);
        SelectionBar.RowSpacing = tiny ? 8 : 0;
        Review.Content = compact ? "Zkontrolovat" : "Zkontrolovat výběr";
        Grid.SetColumnSpan(NextStep, compact ? 3 : 1);
        FooterDivider.Visibility = Show(!compact);
        Grid.SetRow(Prevention, compact ? 1 : 0);
        Grid.SetColumn(Prevention, compact ? 0 : 2);
        Grid.SetColumnSpan(Prevention, compact ? 3 : 1);
    }

    void OpenMenu(object sender, RoutedEventArgs e) => Shell.IsPaneOpen = !Shell.IsPaneOpen;
    void CloseMenu()
    {
        if (Shell.DisplayMode == SplitViewDisplayMode.Overlay) Shell.IsPaneOpen = false;
    }

    void Navigate(object sender, RoutedEventArgs e)
    {
        CloseMenu();
        cleanupPage = sender != OverviewLink;
        if (sender != CleanupLink)
        {
            Search.Text = "";
            SelectedOnly.IsChecked = false;
        }
        FilterChoices();
    }

    void ExpandFolders(object sender, RoutedEventArgs e)
    {
        expanded = !expanded;
        ArrangeCards();
    }

    static void ArrangeGrid(Grid grid, int columns, bool? firstRowOnly = null)
    {
        grid.ColumnDefinitions.Clear();
        grid.RowDefinitions.Clear();
        for (int i = 0; i < columns; ++i)
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        int index = 0;
        foreach (FrameworkElement item in grid.Children)
        {
            if (firstRowOnly.HasValue) item.Visibility = Show(!firstRowOnly.Value || index < columns);
            if (item.Visibility == Visibility.Collapsed) continue;
            if (index % columns == 0) grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            Grid.SetColumn(item, index % columns);
            Grid.SetRow(item, index / columns);
            ++index;
        }
    }

    void ArrangeCards()
    {
        int columns = Math.Clamp((int)(Results.ActualWidth + 14) / 182, 1, 4);
        int count = Folders.Children.Count;
        Expand.Visibility = Show(count > columns);
        Expand.Content = expanded ? "Sbalit" : $"Zobrazit vše ({count})";
        FolderTitle.Text = count == 0 ? "Žádná započítaná data."
            : expanded || count <= columns ? "Kategorie" : "Největší kategorie";
        ArrangeGrid(Folders, columns, !expanded);
        ArrangeGrid(Choices, Math.Max(1, (int)(Results.ActualWidth + 16) / 280));
    }

    static string Size(ulong bytes)
    {
        string[] units = ["B", "kB", "MB", "GB", "TB", "PB"];
        double value = bytes;
        int i = 0;
        while (value >= 1000 && i < units.Length - 1) { value /= 1000; ++i; }
        return $"{value:0.##} {units[i]}";
    }

    static ulong Sum(IEnumerable<Candidate> items) => items.Aggregate(0UL, (sum, item) => sum + item.Bytes);
    static TextBlock Label(string text) => new() { Text = text, TextWrapping = TextWrapping.Wrap };
    static Visibility Show(bool yes) => yes ? Visibility.Visible : Visibility.Collapsed;

    bool Log(string type, string status, string result, object data, string? manager = null)
    {
        if (audit.Write(type, status, result, data, manager)) return true;
        Message.Text += " Nepodařilo se uložit místní deník.";
        return false;
    }

    async void Start(object sender, RoutedEventArgs e)
    {
        Root.Loaded -= Start;
        await Scan();
    }

    async void Refresh(object sender, RoutedEventArgs e) => await Scan();
    async void Reset(object sender, RoutedEventArgs e) { folder = ""; await Scan(); }
    void Stop(object sender, RoutedEventArgs e)
    {
        Engine.uklid_cancel();
        timer.Stop();
        Cancel.IsEnabled = false;
        Progress.Text = "Zastavuji sken…";
        ShowStep("Zastavuji sken", "Po zastavení můžete vybrat jinou složku.");
    }

    void ClearSelection(object sender, RoutedEventArgs e) => ChooseCandidates(selected.ToArray(), false);

    async void Choose(object sender, RoutedEventArgs e)
    {
        if (busy) return;
        try
        {
            var picker = new FolderPicker();
            InitializeWithWindow.Initialize(picker, handle);
            picker.FileTypeFilter.Add("*");
            var item = await picker.PickSingleFolderAsync();
            if (item == null) return;
            if (string.IsNullOrWhiteSpace(item.Path)) { Message.Text = "Vyberte místní složku."; return; }
            folder = item.Path;
            await Scan();
        }
        catch (Exception error) { Message.Text = error.Message; }
    }

    void ShowStep(string title, string detail, bool caution = false)
    {
        StepTitle.Text = title;
        StepDetail.Text = detail;
        StepTitle.Style = GetStyle(caution ? "WarningText" : "Emphasis");
        StepIcon.Visibility = Show(!caution);
        CautionIcon.Visibility = Show(caution);
    }

    void ShowResultStep(Report r)
    {
        string title, detail;
        if (selected.Count > 0)
            (title, detail) = ("Před úklidem", "Ověřte cesty a možnost obnovy všech vybraných položek.");
        else if (movedToTrash)
            (title, detail) = ("Po přesunu do Koše", "Před vysypáním Koše ověřte, že vše funguje.");
        else if (r.Candidates.FirstOrDefault() is Candidate item)
            (title, detail) = ("Největší návrh ze skenu", $"Ověřte, zda lze obnovit {item.Name} ({Size(item.Bytes)}).");
        else if (r.Categories.FirstOrDefault() is Category category)
            (title, detail) = (r.Skipped > 0 ? $"Bez návrhů · vynecháno {r.Skipped:N0}" : "Bez návrhů k úklidu",
                               $"Projděte kategorii {category.Name} ({Size(category.Bytes)}).");
        else if (r.Skipped > 0)
            (title, detail) = ($"Vynecháno {r.Skipped:N0}", "Ověřte přístup ke složce a zopakujte sken.");
        else
            (title, detail) = ("Žádná započítaná data", "Zkuste prohledat jinou složku.");
        if (lowSpace is ulong free) ShowStep($"Málo místa · zbývá {Size(free)}", detail, true);
        else ShowStep(title, detail, r.Files == 0 && r.Skipped > 0);
    }

    void ShowTip(int index)
    {
        tipIndex = index;
        TipTitle.Text = $"Tip pro příště  ·  {index + 1}/{tips.Length}";
        TipText.Text = tips[index];
    }

    void NextTip(object sender, RoutedEventArgs e) => ShowTip((tipIndex + 1) % tips.Length);

    void SetBusy(bool active, bool cleaning = false)
    {
        busy = active;
        Home.IsEnabled = ChooseFolder.IsEnabled = Rescan.IsEnabled = !active;
        Busy.Visibility = Show(active);
        Spinner.IsActive = active;
        Cancel.IsEnabled = true;
        Cancel.Visibility = Show(!cleaning);
        Progress.Text = cleaning ? "Kontroluji výběr a přesouvám do Koše…" : "Procházím soubory…";
        Search.IsEnabled = !active && ChoiceScroll.Visibility == Visibility.Visible;
        if (!active) return;
        ChoiceScroll.Visibility = Navigation.Visibility = SelectionBar.Visibility = Incomplete.Visibility = Visibility.Collapsed;
        if (cleaning) ShowStep("Probíhá úklid", "Počkejte na ověření výsledku a nový sken.");
        else ShowStep("Probíhá sken", "Počkejte na výsledky. Sken nic nemaže.");
    }

    async Task Scan(string note = "", bool moved = false)
    {
        if (busy) return;
        selected.Clear();
        movedToTrash = moved;
        lowSpace = null;
        tips[0] = generalTip;
        ShowTip(0);
        SetBusy(true);
        Message.Text = note;
        Home.Visibility = Show(folder.Length > 0);
        Scope.Text = folder.Length == 0 ? "Domovská složka a programy" : folder;
        ToolTipService.SetToolTip(Scope, Scope.Text);
        audit = new Audit(folder);
        Log("scan", "ok", "Zahájen sken bez mazání.", new {});
        try
        {
            Engine.uklid_begin();
            timer.Start();
            var (report, space) = await Task.Run(() => (Engine.Scan(folder), Engine.LowSpace(folder)));
            lowSpace = space;
            Render(report);
            ChoiceScroll.Visibility = Navigation.Visibility = Visibility.Visible;
            Log("scan", report.Skipped == 0 ? "ok" : "partial", "Dokončen sken přístupných dat.", new {
                scanned_bytes = report.Bytes, files = report.Files, skipped = report.Skipped,
                estimated_bytes = Sum(report.Candidates), candidates = report.Candidates.Length,
                project_count = report.Development.Projects.Length,
                project_estimate_bytes = report.Development.Projects.Aggregate(0UL, (sum, group) => sum + group.Reclaimable),
                inventory_counts = report.Development.Inventory.ToDictionary(p => p.Title, p => p.Rows.Length),
                development_bytes = report.Development.Groups.ToDictionary(g => g.Name, g => g.Bytes),
                category_bytes = report.Categories.ToDictionary(c => c.Name, c => c.Bytes)
            });
        }
        catch (Exception error)
        {
            Message.Text += " " + error.Message;
            Incomplete.Visibility = Visibility.Visible;
            ShowStep("Sken není dokončený", "Zopakujte sken nebo vyberte jinou složku.", true);
            Log("scan", error.Message == "Sken byl zastaven." ? "skipped" : "failed", "Sken nedokončen.", new {});
        }
        finally { timer.Stop(); SetBusy(false); }
    }

    void Render(Report r)
    {
        tips[0] = r.Categories.FirstOrDefault()?.Name switch {
            "Vývoj" => "Po dokončení projektu zkontrolujte, která sestavení ještě potřebujete.",
            "Fotky" or "Videa" => "Velká videa a fotky zálohujte na jiný disk a ověřte, že kopie otevřete.",
            "Cache" => "U aplikací, které to umožňují, nastavte limit velikosti cache.",
            "Programy" => "Po aktualizaci ověřte, zda ještě potřebujete starší verzi aplikace.",
            _ => generalTip
        };
        ShowTip(0);
        ShowResultStep(r);
        Scope.Text = r.Scope;
        ToolTipService.SetToolTip(Scope, r.Scope);
        Scanned.Text = $"{Size(r.Bytes)} prohledáno  ·  {r.Files:N0} souborů";
        Estimate.Text = $"{Size(Sum(r.Candidates))} celkový odhad po vysypání Koše · Cache a výstupy beze změn alespoň 7 dní.";
        Estimate.Visibility = Show(r.Candidates.Length > 0);
        Skipped.Text = $"Vynecháno {r.Skipped:N0} položek včetně odkazů, Koše a nepřístupných cest. Zobrazené velikosti jsou logické.";
        Chart.Children.Clear();
        Chart.ColumnDefinitions.Clear();
        Categories.Children.Clear();
        Folders.Children.Clear();
        Choices.Children.Clear();
        checks.Clear();
        cleanupPage = expanded = false;
        Search.Text = "";
        SelectedOnly.IsChecked = false;
        SelectedOnly.Visibility = Show(r.Candidates.Length > 0);
        CleanupCount.Text = $"K úklidu ({r.Candidates.Length})";
        Projects.Tag = r;
        ProjectCount.Text = $"Projekty ({r.Development.Projects.Length})";
        Projects.Visibility = Show(r.Development.Projects.Length > 0);
        Analysis.Visibility = Show(r.Development.Inventory.Length > 0);
        foreach (var c in r.Categories) AddCategory(r, c);
        foreach (var item in r.Candidates) AddChoice(item);
        FilterChoices();
    }

    void AddCategory(Report r, Category c)
    {
        var (hex, glyph) = c.Name switch {
            "Vývoj" => (0x8676E5, "\uE943"), "Programy" => (0x4699DC, "\uECA5"),
            "Fotky" => (0xEC8B55, "\uEB9F"), "Cache" => (0x30AB96, "\uE7B8"),
            "Dokumenty" => (0xCB74B0, "\uE8A5"), "Stažené" => (0xDBAA34, "\uE896"),
            "Videa" => (0xDD6C83, "\uE714"), "Hudba" => (0x77AE69, "\uE8D6"),
            "Archivy" => (0x459CAF, "\uE7B8"), _ => (0x909BB0, "\uE8B7")
        };
        var color = Windows.UI.Color.FromArgb(255, (byte)(hex >> 16), (byte)(hex >> 8 & 255), (byte)(hex & 255));
        var brush = new SolidColorBrush(color);
        double share = r.Bytes == 0 ? 0 : (double)c.Bytes / r.Bytes;
        string percent = share > 0 && share < 0.01 ? "<1 %" : share.ToString("P0");
        string description = $"{c.Name}, {percent}, {Size(c.Bytes)}";
        async void Open(object sender, RoutedEventArgs args)
        {
            CloseMenu();
            if (c.Name == "Vývoj") await DevelopmentDetails(r, c.Bytes);
            else await Details(c);
        }

        var block = new Border { Background = brush, Margin = new Thickness(0, 0, 2, 0), CornerRadius = new CornerRadius(3) };
        Chart.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(share, GridUnitType.Star) });
        Grid.SetColumn(block, Chart.Children.Count);
        ToolTipService.SetToolTip(block, description);
        Chart.Children.Add(block);

        var link = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        link.Children.Add(new FontIcon { Glyph = glyph, FontSize = 16, Foreground = brush });
        link.Children.Add(Label(c.Name));
        var button = new Button { Content = Row(link, Label(percent)), Style = GetStyle("NavButton") };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, description);
        ToolTipService.SetToolTip(button, description);
        button.Click += Open;
        Categories.Children.Add(button);

        var shape = new Grid();
        shape.Children.Add(new Border {
            Background = brush, Opacity = 0.34, Width = 74, Height = 24, CornerRadius = new CornerRadius(12, 15, 0, 0),
            VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left
        });
        shape.Children.Add(new Border {
            Background = brush, Opacity = 0.32, Margin = new Thickness(0, 10, 0, 0), CornerRadius = new CornerRadius(12)
        });
        var info = new StackPanel { Style = GetStyle("Card"), Padding = new Thickness(14), Spacing = 14 };
        info.Children.Add(Row(new FontIcon { Glyph = glyph, FontSize = 18, HorizontalAlignment = HorizontalAlignment.Left },
                              new FontIcon { Glyph = "\uE8A7", FontSize = 12 }));
        info.Children.Add(Row(Label(c.Name), new TextBlock { Text = Size(c.Bytes), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold }));
        var front = new Grid { Margin = new Thickness(0, 16, 0, 0) };
        front.Children.Add(info);
        front.Children.Add(new Border { Background = brush, Opacity = 0.17, CornerRadius = new CornerRadius(16) });
        shape.Children.Add(front);
        var tile = new Button { Content = shape, Style = GetStyle("NavButton"), Padding = new Thickness(0) };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(tile, description);
        tile.Click += Open;
        tile.PointerEntered += (_, _) => block.Opacity = 0.6;
        tile.PointerExited += (_, _) => block.Opacity = 1;
        Folders.Children.Add(tile);
    }

    void AddChoice(Candidate item)
    {
        var check = new CheckBox {
            Content = Label(item.Name), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, MinWidth = 0,
            HorizontalContentAlignment = HorizontalAlignment.Stretch, HorizontalAlignment = HorizontalAlignment.Stretch
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(check, $"{item.Name}, {Size(item.Bytes)}, {item.Path}");
        check.Click += (_, _) => ChooseCandidates([item], check.IsChecked == true);
        var card = new StackPanel { Style = GetStyle("Card") };
        checks[item] = (check, card);
        var image = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri($"ms-appx:///art/ridge-{(item.Id + 5) % 6}.jpg"));
        var cover = new Button {
            Height = 66, HorizontalAlignment = HorizontalAlignment.Stretch, BorderThickness = new Thickness(0),
            HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch,
            CornerRadius = new CornerRadius(15, 15, 0, 0), Padding = new Thickness(0), IsTabStop = false,
            Content = new Border {
                CornerRadius = new CornerRadius(15, 15, 0, 0),
                Background = new ImageBrush { ImageSource = image, Stretch = Stretch.UniformToFill }
            }
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(cover, $"Změnit výběr · {item.Name}");
        cover.Click += (_, _) => ChooseCandidates([item], !selected.Contains(item));
        card.Children.Add(cover);
        var text = new StackPanel { Padding = new Thickness(14, 2, 14, 14), Spacing = 5 };
        var amount = new TextBlock { Text = Size(item.Bytes), VerticalAlignment = VerticalAlignment.Center,
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
        text.Children.Add(Row(check, amount));
        var path = Location(item.Path);
        path.MaxLines = 2;
        path.TextTrimming = TextTrimming.CharacterEllipsis;
        ToolTipService.SetToolTip(path, item.Path);
        text.Children.Add(Row(path, Reveal(item.Path)));
        var reason = Label(item.Reason);
        reason.Style = GetStyle("Note");
        text.Children.Add(reason);
        card.Children.Add(text);
        Choices.Children.Add(card);
    }

    static bool Matches(string query, string name, string? path) =>
        query.Length == 0 || name.Contains(query, StringComparison.CurrentCultureIgnoreCase) ||
        path?.Contains(query, StringComparison.CurrentCultureIgnoreCase) == true;

    void FilterChoices(bool resetScroll = true)
    {
        string query = Search.Text.Trim();
        bool only = SelectedOnly.IsChecked == true;
        int visible = 0;
        foreach (var (item, row) in checks)
        {
            bool match = (!only || selected.Contains(item)) && Matches(query, item.Name, item.Path);
            row.Card.Visibility = Show(match);
            if (match) ++visible;
        }
        SelectedOnly.Content = $"Vybrané ({selected.Count})";
        bool overview = !cleanupPage && query.Length == 0;
        Overview.Visibility = Show(overview);
        OverviewLink.Style = GetStyle(overview ? "ActiveNav" : "NavButton");
        CleanupLink.Style = GetStyle(overview ? "NavButton" : "ActiveNav");
        Heading.Text = visible == checks.Count ? $"Návrhy k úklidu ({visible})" : $"Návrhy k úklidu ({visible} z {checks.Count})";
        Heading.FontSize = overview ? 18 : 24;
        Empty.Visibility = Show(visible == 0);
        ClearFilter.Visibility = Show(checks.Count > 0);
        ArrangeCards();
        NoMatches.Text = checks.Count == 0 ? "Žádná položka nesplňuje podmínky úklidu."
            : only && selected.Count == 0 ? "Zatím jste nic nevybrali." : "Žádná shoda.";
        if (resetScroll) ChoiceScroll.ChangeView(null, 0, null, true);
    }

    void ChooseCandidates(Candidate[] items, bool enabled)
    {
        foreach (var item in items)
        {
            if (enabled) selected.Add(item); else selected.Remove(item);
            var row = checks[item];
            row.Box.IsChecked = enabled;
            row.Card.Style = GetStyle(enabled ? "SelectedCard" : "Card");
        }
        SelectionTotal.Text = $"Vybráno ({selected.Count})  ·  {Size(Sum(selected))}";
        SelectionBar.Visibility = Show(selected.Count > 0);
        if (Projects.Tag is Report report) ShowResultStep(report);
        if (selected.Count == 0) SelectedOnly.IsChecked = false;
        FilterChoices(false);
    }

    static string DockerEstimate(DockerPlan p)
    {
        string amount = Size(p.EstimatedBytes);
        if (p.OverlapBytes > 0) amount = $"{Size(p.EstimatedBytes - p.OverlapBytes)} až {amount} (sdílená cache)";
        return $"Odhad v Dockeru · {amount}\nObrazy ({p.Images.Length}) {Size(p.ImageBytes)} + build cache ({p.Cache.Length}) {Size(p.CacheBytes)}"
            + (p.Partial ? "\nNeověřené sdílené vrstvy nejsou v odhadu." : "")
            + (p.Blocked == null ? "" : "\n" + p.Blocked);
    }

    static string SdkEstimate(SdkPlan p) =>
        $"Odhad úspory · {Size(p.EstimatedBytes)}\nVerze SDK ({p.SdkCount})  ·  Zařízení ({p.Devices})"
        + (p.TrashBytes == 0 ? "" : $"\nPo vysypání Koše {Size(p.TrashBytes)}")
        + (p.TrashBytes == 0 || p.TrashOnly ? "" : $"  ·  Trvale {Size(p.EstimatedBytes - p.TrashBytes)}");

    Task RemoveSdk(SdkPreview preview)
    {
        var p = preview.Plan;
        var counts = new {sdk_packages = p.SdkCount, devices = p.Devices, trash_bytes = p.TrashBytes, estimated_bytes = p.EstimatedBytes};
        return RemoveManaged("SDK a simulátory", p.Items.Length, counts, () => Engine.RemoveSdk(preview.Token, handle));
    }

    async Task RemoveDocker(DockerPreview preview)
    {
        var p = preview.Plan;
        int total = p.Images.Length + p.Cache.Length;
        if (busy || folder.Length != 0 || p.Blocked != null || total == 0) return;
        var counts = new { docker_images = p.Images.Length, build_cache = p.Cache.Length,
            estimated_bytes = p.EstimatedBytes, overlap_bytes = p.OverlapBytes, partial_estimate = p.Partial };
        await RemoveManaged("Docker", total, counts, () => Engine.RemoveDocker(preview.Token));
    }

    async Task RemoveManaged(string title, int total, object counts, Func<RemovalOutcome> action)
    {
        if (busy || folder.Length != 0 || total == 0) return;
        if (!Log("plan", "ok", $"{title} · potvrzeno odebrání podle náhledu.", counts, title)) return;
        SetBusy(true, true);
        Progress.Text = $"{title} · ověřuji a odebírám výběr…";
        try
        {
            Engine.uklid_begin();
            var result = await Task.Run(action);
            string status = result.Success ? "ok" : result.Removed > 0 ? "partial" : "failed";
            Message.Text = $"{title} · ověřeno odebrání {result.Removed} z {total} položek.";
            if (!result.Success) Message.Text += " Zbytek nelze potvrdit. Zkontrolujte nový sken.";
            if (result.CacheReclaimed is ulong bytes) Message.Text += $" Docker hlásí za build cache {Size(bytes)}.";
            var outcome = new { counts, removed = result.Removed, cache_reclaimed_bytes = result.CacheReclaimed };
            Log("cleanup", status, $"{title} · výsledek cíleného odebrání.", outcome, title);
            Log("verify", result.Verified ? status : "blocked", $"{title} · kontrola odebraných položek.", outcome, title);
        }
        catch (Exception error)
        {
            Message.Text = error.Message;
            Log("cleanup", "blocked", "Odebrání nelze potvrdit. Následuje nový sken.", counts, title);
        }
        finally { SetBusy(false); }
        await Scan(Message.Text);
    }

    async void OpenDevelopment(object sender, RoutedEventArgs e)
    {
        CloseMenu();
        if (!busy && Projects.Tag is Report report && report.Categories.FirstOrDefault(c => c.Name == "Vývoj") is Category category)
            await DevelopmentDetails(report, category.Bytes, sender == Analysis ? 2 : 1);
    }

    async Task DevelopmentDetails(Report report, ulong total, int initialTab = 0)
    {
        var data = report.Development;
        var choices = report.Candidates.ToDictionary(c => c.Id);
        var panel = new StackPanel { Spacing = 10 };
        var mode = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
        mode.Items.Add("Podle typu");
        mode.Items.Add($"Projekty ({data.Projects.Length})");
        var section = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch };
        if (data.Inventory.Length > 0)
        {
            mode.Items.Add("Analýza");
            foreach (var p in data.Inventory) section.Items.Add($"{p.Title} ({p.Rows.Length})");
            section.SelectedIndex = 0;
        }
        mode.SelectedIndex = initialTab;
        var back = new Button { Content = "‹  Zpět" };
        var analysis = new Button { Content = "Podrobná analýza" };
        var heading = Label("");
        var filter = new CheckBox {Content = "Jen s návrhem úklidu"};
        var search = new TextBox { PlaceholderText = "Hledat název nebo cestu" };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(search, "Hledat ve Vývoji");
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(mode, "Zobrazení");
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(section, "Přehled");
        var body = new StackPanel { Spacing = 12 };
        var scroll = new ScrollViewer {Content = body, MaxHeight = 320};
        panel.Children.Add(mode);
        panel.Children.Add(section);
        panel.Children.Add(back);
        panel.Children.Add(analysis);
        panel.Children.Add(heading);
        panel.Children.Add(search);
        panel.Children.Add(filter);
        panel.Children.Add(scroll);
        var footer = Label("");
        panel.Children.Add(footer);
        DevGroup? opened = null;
        var sdkIds = new HashSet<ulong>();
        SdkPreview? sdk = null;
        bool showingSdk = false;
        Func<Task>? confirmed = null;
        var dockerIds = new HashSet<ulong>();
        DockerPreview? docker = null;
        var reset = new Button { Content = "Zrušit výběr" };
        var review = new Button { Content = "Zkontrolovat výběr", Style = (Style)Application.Current.Resources["PrimaryAction"] };
        var selectionBar = Row(reset, review);
        panel.Children.Add(selectionBar);
        var dialog = new ContentDialog { XamlRoot = Root.XamlRoot, RequestedTheme = Root.RequestedTheme, Title = "Vývoj", CloseButtonText = "Hotovo",
            DefaultButton = ContentDialogButton.Close, Content = panel };
        Candidate[] ProjectItems(DevGroup group) => group.Items.Select(i => data.Items[i].Candidate)
            .OfType<ulong>().Select(id => choices[id]).ToArray();
        Candidate[] ProjectSelection() => data.Projects.SelectMany(ProjectItems).Where(selected.Contains).Distinct().ToArray();

        void ProjectFooter()
        {
            var items = ProjectSelection();
            int count = data.Projects.Count(group => ProjectItems(group).Any(selected.Contains));
            footer.Text = items.Length == 0 ? "Vyberte ověřené výstupy více projektů. V detailu můžete výběr upravit."
                : $"Odhad úspory · {Size(Sum(items))}   ·   Projekty ({count})   ·   Položky ({items.Length})";
            selectionBar.Visibility = Show(items.Length > 0);
            review.IsEnabled = items.Length > 0;
        }

        void SdkFooter()
        {
            footer.Text = sdk == null ? "Výběr platí pro SDK i emulátory. Položky bez zaškrtávacího pole nelze odebrat." : SdkEstimate(sdk.Plan);
            selectionBar.Visibility = Show(sdk != null);
            review.IsEnabled = sdk != null;
        }
        void UpdateSdk()
        {
            try
            {
                sdk = Engine.PreviewSdk(sdkIds.ToArray());
                SdkFooter();
            }
            catch (Exception error)
            {
                sdkIds.Clear();
                sdk = null;
                Draw();
                footer.Text = error.Message;
            }
        }
        void DockerFooter()
        {
            footer.Text = docker == null ? "Vyberte obrazy nebo build cache. Výběr se potvrzuje zvlášť." : DockerEstimate(docker.Plan);
            selectionBar.Visibility = Show(docker != null);
            review.IsEnabled = docker != null && docker.Plan.Blocked == null;
        }
        async Task UpdateDocker()
        {
            docker = null;
            selectionBar.Visibility = Visibility.Collapsed;
            panel.IsHitTestVisible = false;
            search.IsEnabled = scroll.IsEnabled = mode.IsEnabled = section.IsEnabled = false;
            footer.Text = "Přepočítávám sdílené vrstvy…";
            try
            {
                var ids = dockerIds.ToArray();
                docker = await Task.Run(() => Engine.PreviewDocker(ids));
                DockerFooter();
            }
            catch (Exception error)
            {
                dockerIds.Clear();
                Draw();
                footer.Text = error.Message;
            }
            finally
            {
                panel.IsHitTestVisible = true;
                search.IsEnabled = scroll.IsEnabled = mode.IsEnabled = section.IsEnabled = true;
            }
        }
        reset.Click += async (_, _) => {
            if (mode.SelectedIndex == 1)
            {
                ChooseCandidates(ProjectSelection(), false);
            }
            else if (showingSdk) { sdkIds.Clear(); UpdateSdk(); }
            else { dockerIds.Clear(); await UpdateDocker(); }
            Draw();
        };
        review.Click += (_, _) => {
            var content = new StackPanel { Spacing = 10 };
            var change = new Button { Content = "‹  Zpět k výběru" };
            change.Click += (_, _) => {
                confirmed = null;
                dialog.PrimaryButtonText = "";
                dialog.CloseButtonText = "Hotovo";
                dialog.Title = "Vývoj";
                dialog.Content = panel;
            };
            content.Children.Add(change);
            int count;
            string confirm = "Trvale odebrat";
            if (mode.SelectedIndex == 1)
            {
                var items = ProjectSelection();
                if (items.Length == 0) return;
                count = items.Length;
                confirm = "Přesunout do Koše";
                ListTrash(content, items);
                dialog.Title = "Přesunout výstupy projektů do Koše?";
                dialog.CloseButtonText = "Zrušit";
                confirmed = () => MoveToTrash(items);
            }
            else if (showingSdk && sdk is SdkPreview selectedSdk)
            {
                var p = selectedSdk.Plan;
                count = p.Items.Length;
                content.Children.Add(Label(SdkEstimate(p)));
                confirm = p.Confirm;
                content.Children.Add(Label(p.TrashBytes > 0
                    ? "Do Koše půjdou celé verze včetně jejich balíčků. Aplikace Úklid Koš nevysype. Ověřte i projekty mimo sken."
                    : "Trvalé odebrání bez Koše. Ověřte výchozí verze a projekty mimo sken."));
                if (p.Devices > 0) content.Children.Add(Label("S emulátory ztratíte aplikace, snímky i místní data. Nejdřív je zálohujte."));
                foreach (var item in p.Items)
                {
                    content.Children.Add(Row(Label($"{item.Action} · {item.Name} · {Size(item.Bytes)}"), Reveal(item.Path)));
                    content.Children.Add(Location(item.Path));
                }
                dialog.Title = p.TrashOnly ? "Přesunout vybrané verze do Koše?" : p.TrashBytes > 0 ? "Část výběru se odebere trvale" : "Trvale odebrat vybrané položky?";
                confirmed = () => RemoveSdk(selectedSdk);
            }
            else if (!showingSdk && docker is DockerPreview selectedDocker && selectedDocker.Plan.Blocked == null)
            {
                var p = selectedDocker.Plan;
                count = p.Images.Length + p.Cache.Length;
                content.Children.Add(Label(DockerEstimate(p)));
                content.Children.Add(Label("Bez přesunu do Koše. Obraz může být jedinou kopií. Další sestavení může trvat déle. Velikosti obrazů zahrnují sdílené vrstvy. Místo na PC se nemusí uvolnit hned."));
                foreach (var item in p.Images.Concat(p.Cache))
                {
                    string kind = item.Id.StartsWith("sha256:", StringComparison.Ordinal) ? "Obraz" : "Build cache";
                    content.Children.Add(Label($"{kind} · {item.Name} · {Size(item.Bytes)}"));
                    content.Children.Add(Location(item.Id));
                }
                dialog.Title = "Trvale odebrat z Dockeru?";
                confirmed = () => RemoveDocker(selectedDocker);
            }
            else return;
            dialog.Content = new ScrollViewer { Content = content, MaxHeight = 390 };
            dialog.PrimaryButtonText = $"{confirm} ({count})";
        };
        string Saving(ulong bytes) => bytes > 0 ? $"K úklidu · {Size(bytes)}" : "Bez ověřeného návrhu";

        FrameworkElement InventoryRow(InventoryEntry item)
        {
            var card = new StackPanel { Style = GetStyle("Card"), Padding = new Thickness(12) };
            string size = item.Bytes is ulong b ? Size(b) : "Nezjištěno";
            var label = Label($"{item.Name}   ·   {size}");
            label.IsTextSelectionEnabled = true;
            if (item.SdkId is ulong sdkId && item.Path != null)
            {
                label.IsTextSelectionEnabled = false;
                var check = new CheckBox { Content = label, IsChecked = sdkIds.Contains(sdkId) };
                check.Click += (_, _) => {
                    if (check.IsChecked == true) sdkIds.Add(sdkId); else sdkIds.Remove(sdkId);
                    UpdateSdk();
                };
                card.Children.Add(Row(check, Reveal(item.Path)));
            }
            else if (item.DockerId is ulong id)
            {
                label.IsTextSelectionEnabled = false;
                var check = new CheckBox { Content = label, IsChecked = dockerIds.Contains(id) };
                check.Click += async (_, _) => {
                    if (check.IsChecked == true) dockerIds.Add(id); else dockerIds.Remove(id);
                    await UpdateDocker();
                };
                card.Children.Add(check);
            }
            else card.Children.Add(item.Path == null ? label : Row(label, Reveal(item.Path)));
            if (item.Unique is ulong unique) card.Children.Add(Label($"Nesdílené vrstvy · {Size(unique)}"));
            var status = Label(item.Status);
            status.Style = GetStyle(item.Status switch {
                "Prověřit" => "WarningText", "Obnovitelná cache" => "PositiveText", _ => "Note"
            });
            card.Children.Add(status);
            card.Children.Add(Label(item.Reason));
            return card;
        }

        FrameworkElement Detail(DevItem item, bool projects)
        {
            string? owner = projects ? item.Kind : Path.GetFileName(item.Project);
            string file = Path.GetFileName(item.Path);
            var entry = new StackPanel { Style = GetStyle("Card"), Padding = new Thickness(12) };
            var title = string.IsNullOrEmpty(owner) || owner == file ? file : $"{owner} · {file}";
            entry.Children.Add(Row(Label($"{title}   ·   {Size(item.Bytes)}"), Reveal(item.Path)));
            entry.Children.Add(Location(item.Path));
            if (item.Candidate is ulong id && choices.TryGetValue(id, out var choice))
            {
                var check = new CheckBox { Content = Saving(item.Reclaimable), IsChecked = selected.Contains(choice) };
                check.Click += (_, _) => {
                    ChooseCandidates([choice], check.IsChecked == true);
                    if (projects) ProjectFooter();
                };
                entry.Children.Add(check);
            }
            else entry.Children.Add(Label(Saving(0)));
            entry.Children.Add(Label(item.Advice));
            return entry;
        }

        FrameworkElement GroupRow(DevGroup group)
        {
            var info = new StackPanel {Spacing = 4};
            info.Children.Add(Row(Label(group.Name), Label($"{Size(group.Bytes)}   ›")));
            if (group.Path != null) info.Children.Add(Location(group.Path));
            if (group.NodeModulesBytes is ulong bytes) info.Children.Add(Label($"node_modules · {Size(bytes)}"));
            info.Children.Add(Label(Saving(group.Reclaimable)));
            var button = new Button {
                Content = info, HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch
            };
            button.Click += (_, _) => {opened = group; ChangePage();};
            if (group.Path == null) return button;
            var row = Row(button, Reveal(group.Path));
            var items = ProjectItems(group);
            if (items.Length == 0) return row;
            int count = items.Count(selected.Contains);
            var check = new CheckBox {
                IsChecked = count == 0 ? false : count == items.Length ? true : null,
                MinWidth = 32
            };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(check, $"Vybrat obnovitelná data · {group.Name}");
            check.Click += (_, _) => {
                bool enable = !items.All(selected.Contains);
                ChooseCandidates(items, enable);
                check.IsChecked = enable;
                ProjectFooter();
            };
            return Row(row, check);
        }

        void Draw()
        {
            bool projects = mode.SelectedIndex == 1;
            bool inventory = mode.SelectedIndex == 2 && section.SelectedIndex >= 0;
            filter.Visibility = Show(!inventory);
            section.Visibility = Show(inventory);
            analysis.Visibility = Show(opened?.Path == null && opened != null && data.Inventory.Any(p => p.Owner == opened.Name));
            footer.Text = inventory ? "Jen pro kontrolu. Tyto položky nejsou v odhadu úklidu." : "Výběr potvrdíte na hlavní obrazovce.";
            selectionBar.Visibility = Visibility.Collapsed;
            if (projects) ProjectFooter();
            bool only = filter.IsChecked == true;
            string query = search.Text.Trim();
            mode.Visibility = Show(opened == null);
            back.Visibility = Show(opened != null);
            body.Children.Clear();
            scroll.ChangeView(null, 0, null, true);
            IEnumerable<FrameworkElement> rows;
            if (inventory)
            {
                var current = data.Inventory[section.SelectedIndex];
                heading.Text = current.Note;
                showingSdk = current.Owner == "SDK";
                if (showingSdk) SdkFooter();
                else if (current.Owner == "Docker") DockerFooter();
                rows = current.Rows.Where(i => Matches(query, i.Name, i.Path)).Select(InventoryRow);
            }
            else if (opened is DevGroup group)
            {
                heading.Text = $"{group.Name}  ·  {Size(group.Bytes)}  ·  {Saving(group.Reclaimable)}";
                rows = group.Items.Select(i => data.Items[i]).Where(i => (!only || i.Reclaimable > 0) && Matches(query, i.Kind, i.Path))
                    .Select(i => Detail(i, projects));
            }
            else
            {
                var groups = projects ? data.Projects : data.Groups;
                var bytes = groups.Aggregate(0UL, (sum,g) => sum + g.Bytes);
                var savings = groups.Aggregate(0UL, (sum,g) => sum + g.Reclaimable);
                heading.Text = $"{Size(bytes)}  ·  {Saving(savings)}";
                if (projects) heading.Text += $"  ·  Mimo projekty {Size(total - bytes)}";
                rows = groups.Where(g => (!only || g.Reclaimable > 0) && Matches(query, g.Name, g.Path)).Select(GroupRow);
            }
            // Materialize only the visible batch of native controls.
            var more = new Button { Content = "Zobrazit další" };
            var iterator = rows.GetEnumerator();
            void Append()
            {
                body.Children.Remove(more);
                for (int i = 0; i < 40; ++i)
                {
                    if (!iterator.MoveNext()) { iterator.Dispose(); return; }
                    body.Children.Add(iterator.Current);
                }
                body.Children.Add(more);
            }
            more.Click += (_, _) => Append();
            Append();
            if (body.Children.Count == 0) body.Children.Add(Label(query.Length > 0 ? "Žádná shoda."
                : inventory ? "Přehled neobsahuje žádné položky." : only ? "Žádný návrh k úklidu." : "Žádné rozpoznané projekty."));
        }
        void ChangePage()
        {
            if (search.Text.Length > 0) search.Text = "";
            else Draw();
        }
        search.TextChanged += (_, _) => Draw();
        back.Click += (_, _) => { opened = null; ChangePage(); };
        analysis.Click += (_, _) => {
            var index = Array.FindIndex(data.Inventory, p => p.Owner == opened?.Name);
            if (index < 0) return;
            opened = null;
            section.SelectedIndex = index;
            mode.SelectedIndex = 2;
        };
        section.SelectionChanged += (_, _) => ChangePage();
        mode.SelectionChanged += (_, _) => ChangePage();
        filter.Click += (_, _) => Draw();
        Draw();
        if (await dialog.ShowAsync() == ContentDialogResult.Primary && confirmed != null && dialog.PrimaryButtonText.Length > 0)
            await confirmed();
        else
        {
            try
            {
                if (sdkIds.Count != 0) Engine.PreviewSdk([]);
                if (dockerIds.Count != 0) await Task.Run(() => Engine.PreviewDocker([]));
            }
            catch (Exception error) { Message.Text = error.Message; }
        }
    }

    static Grid Row(FrameworkElement left, FrameworkElement right)
    {
        var row = new Grid {ColumnSpacing = 8};
        row.ColumnDefinitions.Add(new ColumnDefinition {Width = new GridLength(1, GridUnitType.Star)});
        row.ColumnDefinitions.Add(new ColumnDefinition {Width = GridLength.Auto});
        Grid.SetColumn(right, 1);
        row.Children.Add(left);
        row.Children.Add(right);
        return row;
    }

    static TextBlock Location(string path) => new() {
        Text = path, IsTextSelectionEnabled = true, TextWrapping = TextWrapping.Wrap, FontSize = 12,
        Style = GetStyle("Note")
    };

    Button Reveal(string path)
    {
        var button = new Button {Content = new FontIcon {Glyph = "\uE8B7", FontSize = 16}};
        ToolTipService.SetToolTip(button, "Ukázat v Průzkumníku");
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, "Ukázat v Průzkumníku");
        button.Click += (_, _) => {
            try
            {
                Process.Start(new ProcessStartInfo(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"),
                    $"/select,\"{path}\"") { UseShellExecute = false });
            }
            catch (Exception error) { Message.Text = error.Message; }
        };
        return button;
    }

    async Task Details(Category category)
    {
        var panel = new StackPanel { Spacing = 12 };
        var search = new TextBox { PlaceholderText = "Hledat název nebo cestu" };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(search, "Hledat v kategorii");
        var list = new StackPanel { Spacing = 14 };
        var scroll = new ScrollViewer {Content = list, MaxHeight = 360};
        panel.Children.Add(Label("Největší položky (až 30)"));
        panel.Children.Add(search);
        panel.Children.Add(scroll);
        void Draw()
        {
            list.Children.Clear();
            scroll.ChangeView(null, 0, null, true);
            foreach (var item in category.Items.Where(i => Matches(search.Text.Trim(), i.Path, null)))
            {
                var entry = new StackPanel { Style = GetStyle("Card"), Padding = new Thickness(12) };
                entry.Children.Add(Label($"{Path.GetFileName(item.Path)}  ·  {Size(item.Bytes)}"));
                entry.Children.Add(Location(item.Path));
                list.Children.Add(Row(entry, Reveal(item.Path)));
            }
            if (list.Children.Count == 0) list.Children.Add(Label("Žádná shoda."));
        }
        search.TextChanged += (_, _) => Draw();
        Draw();
        await new ContentDialog {
            XamlRoot = Root.XamlRoot, RequestedTheme = Root.RequestedTheme, Title = $"{category.Name}  ·  {Size(category.Bytes)}", CloseButtonText = "Hotovo",
            Content = panel
        }.ShowAsync();
    }

    async void Confirm(object sender, RoutedEventArgs e)
    {
        if (busy || selected.Count == 0) return;
        var items = selected.OrderByDescending(c => c.Bytes).ToArray();
        var list = new StackPanel { Spacing = 10 };
        ListTrash(list, items);
        var dialog = new ContentDialog {
            XamlRoot = Root.XamlRoot, RequestedTheme = Root.RequestedTheme, Title = "Přesunout do Koše?", PrimaryButtonText = "Přesunout do Koše",
            CloseButtonText = "Zrušit", DefaultButton = ContentDialogButton.Close,
            Content = new ScrollViewer {Content = list, MaxHeight = 340}
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
        await MoveToTrash(items);
    }

    void ListTrash(StackPanel list, Candidate[] items)
    {
        var summary = Label($"Vybráno {items.Length}  ·  odhad po vysypání Koše {Size(Sum(items))}");
        summary.Style = GetStyle("Emphasis");
        list.Children.Add(summary);
        list.Children.Add(Label("Zastavte sestavení. Změněné položky přeskočíme. Před vysypáním Koše ověřte obnovu závislostí a buildů."));
        foreach (var item in items)
        {
            var card = new StackPanel { Style = GetStyle("Card"), Padding = new Thickness(12) };
            card.Children.Add(Row(Label($"{item.Name}  ·  {Size(item.Bytes)}"), Reveal(item.Path)));
            card.Children.Add(Location(item.Path));
            card.Children.Add(Label(item.Reason));
            list.Children.Add(card);
        }
    }

    async Task MoveToTrash(Candidate[] items)
    {
        if (busy || items.Length == 0 || !items.All(selected.Contains)) return;
        if (!Log("plan", "ok", "Potvrzen přesun vybraných obnovitelných dat do Koše.", new {
            items = items.Length, estimated_bytes = Sum(items), rules = items.Select(c => c.Name)
        })) return;
        SetBusy(true, true);
        Message.Text = "";
        int count = 0;
        try
        {
            count = await Engine.Trash(items, handle);
            int skipped = items.Length - count;
            string status = skipped == 0 ? "ok" : count == 0 ? "skipped" : "partial";
            Message.Text = $"V Koši {count} z {items.Length}.";
            if (skipped > 0) Message.Text += " Některé položky se změnily nebo jejich přesun nelze potvrdit.";
            Log("cleanup", status, Message.Text, new {moved = count, skipped});
            int missing = items.Count(c => !Directory.Exists(c.Path));
            Log("verify", missing == count && skipped == 0 ? "ok" : "partial", "Kontrola původních cest.", new {not_found = missing});
        }
        catch (Exception error)
        {
            Message.Text = error.Message;
            Log("cleanup", "failed", "Přesun nedokončen, výsledek není znám.", new {});
        }
        finally { SetBusy(false); }
        await Scan(Message.Text, moved: count > 0);
    }
}
