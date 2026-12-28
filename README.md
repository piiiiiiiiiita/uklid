# Úklid 0.1

Autor: Píta

Nativní přehled úložiště a úklid vývojářských cache. Na Macu a Windows lze odebrat vybrané verze Flutteru, Rustu, Node.js, Pythonu a .NET, balíčky Android SDK, emulátory Androidu, obrazy a build cache Dockeru. Mac podporuje také staré simulátory Apple a formule Homebrew. Sdílené jádro je v Rustu. Na Macu a iPhonu je rozhraní ve SwiftUI, na Windows ve WinUI 3. Aplikace zpracovává metadata místně a nepotřebuje server ani webový prohlížeč.

## Stažení

Hotovou aplikaci stáhni z [posledního vydání na GitHubu](https://github.com/piiiiiiiiiita/uklid/releases/latest). V části **Assets** vyber balíček pro svůj počítač.

Pro další vývoj začni v [předávacím souboru](HANDOFF.md). Testovací sestavení jednotlivých commitů jsou v [GitHub Actions](https://github.com/piiiiiiiiiita/uklid/actions/workflows/build.yml).

| Balíček | Jak ho spustit |
| --- | --- |
| `Uklid-macOS-arm64.zip` | Na Macu s Apple Silicon a macOS 13 nebo novějším rozbal ZIP a otevři **Úklid.app**. Aplikace má místní podpis bez notarizace od Applu. |
| `Uklid-Windows-x64.zip` | Na Windows x64 rozbal celý ZIP do samostatné složky a spusť **Úklid.exe**. Ponech vedle něj přiložené knihovny .NET, Windows App SDK a složku `art`. |

## První použití na Macu a ve Windows

Výchozí sken začne po otevření. Vedle výchozího rozsahu lze zvolit jednu složku a sken kdykoli zastavit. Pokud macOS požádá o přístup, rozhodni podle toho, které složky chceš zahrnout.

V dolní části postranního panelu přepni **Vzhled** mezi možnostmi **Systém**, **Světlý** a **Tmavý**. Výchozí volba sleduje nastavení počítače. Aplikace si výběr pamatuje i po zavření. V úzkém okně Windows otevři postranní panel tlačítkem nabídky vlevo nahoře.

1. **Přehled** ukazuje součet prohledaných dat. Barevné úseky odpovídají podílům jednotlivých kategorií v postranním panelu. Největší kategorie mají vlastní karty ve tvaru složek. Volbou **Zobrazit vše** rozbalíš zbývající kategorie.
2. Kliknutím na **Vývoj** otevřeš rozpad podle typů a projektů. Z postranního panelu otevřeš **Projekty** nebo **Analýzu**, pokud pro ně sken našel data. Ostatní kategorie ukazují až 30 největších položek. Ikona složky označí konkrétní položku ve Finderu nebo v Průzkumníku. Na iOS otevře náhled umístění ve vybrané složce.
3. Částka u **Návrhů k úklidu** je odhad pro všechny rozpoznané návrhy. Volba **K úklidu** skryje souhrn kategorií. Hledej podle názvu nebo cesty. Kliknutím na ilustraci nebo název návrh označíš. Úplnou cestu uvidíš po najetí na zkrácený text. Přepínač **Vybrané** zobrazí jen označené položky odpovídající hledání. Před výběrem zkontroluj cesty a ukonči sestavení projektu nebo příslušný správce balíčků.
4. Lišta výběru nad tipy ukazuje počet a velikost všech označených položek včetně těch, které filtr skrývá. Přes **Zrušit výběr** odškrtneš všechny najednou. Otevři **Zkontrolovat výběr** a projdi souhrn. Teprve **Přesunout do Koše** spustí přesun. Po něm následuje nový sken. Koš aplikace nevysypává. Skutečné místo se obvykle uvolní až po jeho vysypání.

Pevná spodní lišta doporučí další krok podle stavu skenu a výběru. Vychází z celého výsledku i při hledání. Šipkou u **Tipu pro příště** přepínáš mezi čtyřmi tipy, jak předcházet zaplnění úložiště. Na iPhonu při menší dostupné výšce otevřeš doporučení i tipy tlačítkem **Tipy**.

Upozornění **Málo místa** se zobrazí, pokud systém po dokončení skenu hlásí méně než 10 % volné kapacity na svazku vybrané složky nebo při výchozím skenu na svazku domovské složky. Údaj se obnoví při dalším skenu. Pokud kapacitu nelze zjistit, aplikace ji z velikosti prohledaných souborů neodhaduje.

Na Macu otevřeš výběr složky přes **⌘O**, nový sken spustíš přes **⌘R** a do hledání přejdeš přes **⌘F**. Ve Windows otevřeš hledání přes **Ctrl+F**. Na iPhonu přepínej mezi přehledem a návrhy k úklidu nad výsledky.

## Vývoj

- **Podle typu** rozdělí celou velikost Vývoje do skupin. Otevři řádek pro podrobnosti, cestu a doporučený postup.
- **Projekty** zobrazí rozpoznané projekty od největšího. Každý má vlastní součet, odhad úklidu a rozpis podle složek. Rozlišíš i stejně pojmenované projekty podle jejich úplné cesty. Celková velikost projektů je podmnožinou pohledu podle typu. Sdílené nástroje mimo projekty zůstávají oddělené.
- **Analýza** se objeví po výchozím skenu na Macu a Windows. Otevřeš ji také ze skupiny Docker nebo SDK přes **Podrobná analýza**. V nabídce zvol přehled. Položky jsou seřazené podle velikosti a u místních složek můžeš otevřít jejich umístění.
- **Jen s návrhem úklidu** skryje řádky bez ověřených kandidátů. Zaškrtnutí projektu vybere jeho obnovitelné položky. Složka projektu a zdroje vždy zůstanou na místě.

| Skupina | Co se jí započítává | Doporučení |
| --- | --- | --- |
| Docker | Lokální data Docker Desktopu, Colimy a konfigurace | Velikost virtuálního disku nevypovídá o využití svazků a obrazů uvnitř. Úklid nespouští zastavený Docker. Vybrané obrazy a build cache lze po potvrzení odebrat přes místní engine. |
| SDK | Například Android SDK, Flutter, Rust toolchainy a simulátory | Ve Vývoji otevři Analýzu a zkontroluj společný výběr SDK a simulátorů. |
| Knihovny | Například balíčky Homebrew, frameworky a binární knihovny v projektu | Před odinstalací přes správce balíčků ověř závislosti. |
| Závislosti | Například node_modules, .venv, Pods, registry a známé cache balíčků | Vybrat lze ověřené instalace npm a podporované cache. |
| Buildy | Například target, build, dist, .next a DerivedData | Vybrané výstupy Next.js, Cargo a Pythonu mají vlastní řádek. Ostatní výstupy mohou obsahovat ručně uložené soubory. |
| Zdroje a Git | Ostatní obsah rozpoznaného projektu a historie repozitáře | Ponechat. |
| Další vývoj | Zbývající vývojové soubory, seskupené podle nástroje nebo nadřazené složky | Zobrazená velikost zahrnuje jen přiřazené soubory. |

[Rozpoznání projektů](src/development.rs) vychází ze značek jako .git, Cargo.toml, package.json, pubspec.yaml, pyproject.toml nebo .sln. Balíčky v monorepu patří do hlavního projektu, vnořený repozitář se počítá zvlášť. Skener vynechává detekci projektů v adresářích závislostí, SDK a vybraných systémových cestách. Rozpoznání podle jmen je orientační. Sken samostatné podsložky nemusí vidět nadřazený projekt.

Velikost řádku nezahrnuje data, která už mají vlastní řádek. Například cache Webpacku se odečte z ostatního obsahu .next. **Bez ověřeného návrhu** znamená, že pro položku skener nenašel bezpečný přesun podle svých pravidel. Další prostor může být dostupný po ruční kontrole.

### Co zabírá místo v node_modules

V **Vývoj → Projekty** vypni **Jen s návrhem úklidu**. Řádek projektu ukazuje součet jeho instalací `node_modules`. Po otevření projektu uvidíš u každé složky správce, velikost, důvody ponechání a samostatný závěr **Bez místní cache**. Podrobné kontroly jsou na Macu a Windows. Na iOS se zobrazuje jen velikost a upozornění na neprovedenou kontrolu.

Sken počítá vnější instalace, vnořené závislosti už jsou v nich zahrnuté. Výstupy uvnitř `.next` zůstávají součástí buildu. Symbolické odkazy se nenásledují. Na Macu se pevné odkazy na stejný soubor v jednom skenu započítají jen jednou. Člen workspace tak může vykázat i 0 B. Sdílené úložiště pnpm a cache Yarn mimo měřenou složku se k ní nepřičítají. Velikost neříká, kolik místa se po odstranění uvolní.

**Podmíněně přes síť** znamená, že [kontrola zámku](src/scan/projects/node.rs) našla přímé závislosti a kontrolní součty pro rozpoznaný typ instalace. **Nepotvrzeno** znamená například chybějící či rozporné údaje, workspace, místní zdroj nebo vlastní konfiguraci registru. U pnpm se porovnává i dostupná kopie zámku v `.pnpm`. Chybějící místní archiv npm blokuje kontrolu původních souborů, ale může být dostupný ke stažení. Úklid nezkouší síť, oprávnění k registrům, běh instalačních skriptů ani sestavení projektu. Nová instalace nezaručí obnovu místních změn v balíčcích.

Pro zkoušku použij samostatnou kopii důvěryhodného projektu v čistém prostředí se správnou verzí správce, bez původních `node_modules`, cache a úložiště balíčků. Nejdřív zkontroluj instalační skripty a místní závislosti. Po instalaci ověř i sestavení a testy.

| Správce | Zkouška se zachováním zámku |
| --- | --- |
| [npm](https://docs.npmjs.com/cli/v11/commands/npm-ci/) se zámkem v2 nebo v3 | `npm ci` v kopii projektu. Příkaz smaže existující `node_modules` v pracovním adresáři. |
| [pnpm](https://pnpm.io/cli/install) se zámkem 6.0 nebo 9.0 | `pnpm install --frozen-lockfile` |
| [Yarn Classic](https://classic.yarnpkg.com/lang/en/docs/cli/install/) | `yarn install --frozen-lockfile` |
| [Moderní Yarn](https://yarnpkg.com/cli/install) s `nodeLinker: node-modules` | `yarn install --immutable`. Samotný Plug’n’Play bez složky `node_modules` se do přehledu nezapočítává. |

Lokální výpis získáš příkazem `target/release/uklid --node-modules`. Na konec můžeš doplnit absolutní cestu ke složce. Obsahuje názvy a cesty projektů. Běžný souhrn CLI zůstává anonymní. Integrační test spustíš přes `cargo test --locked --test node_modules`.

### Úklid více projektů na Macu a Windows

1. Otevři **Vývoj → Projekty** a zapni **Jen s návrhem úklidu**. Zaškrtni několik projektů. U každého můžeš otevřít detail a jednotlivé položky odškrtnout. Pomlčka označuje částečný výběr. Ikonou složky zkontroluješ umístění.
2. Dole se po každé změně přepočítá počet projektů, položek a odhad úspory. Stejná položka má v detailu, v přehledu i na hlavní obrazovce společné ID a počítá se jednou. **Zrušit výběr** v Projektech ponechá zvolené cache mimo projekty.
3. V Projektech otevři **Zkontrolovat výběr**. Uvidíš pouze vybrané projektové položky s cestou, velikostí a pokyny k obnově. **Zpět k výběru** zachová zaškrtnutí. Kontrola na hlavní obrazovce zahrnuje také ostatní vybrané cache.
4. Zastav vývojové servery, instalace a sestavení. Až **Přesunout do Koše** potvrdí zobrazený seznam. Úklid znovu ověří každou položku, nevyhovující přeskočí a po operaci obnoví sken. Před ručním vysypáním Koše vyzkoušej instalaci a sestavení. Úspěch budoucího buildu ani dostupnost všech externích zdrojů nelze zaručit.

| Výstup | Co musí odpovídat | Jak se obnoví |
| --- | --- | --- |
| npm `node_modules` | `package.json`, `package-lock.json` verze 2 nebo 3, skrytý `node_modules/.package-lock.json` verze 3, verze balíčků a obsah souborů v místních archivech npm | V projektu spusť `npm ci`. Může být potřeba síť. |
| Cargo `target/debug/incremental` a `target/release/incremental` | Manifest Cargo, značka `.cargo-lock` a struktura mezivýsledků kompilátoru | Příští sestavení Rustu. |
| Next.js `.next/static/chunks` | Závislost Next.js, skript `next build`, zdroj úvodní stránky, ID buildu a soubory JavaScriptu s otisky uvedené v manifestech. Varianta se složkou `standalone` se vynechává. | Před spuštěním produkční aplikace ji znovu sestav. |
| Webpack `.next/cache/webpack` a `.next/dev/cache/webpack` | Manifest projektu a známá struktura balíků cache | Příští sestavení. |
| Python `__pycache__` | Pouze odpovídající soubory CPythonu s rozpoznanou hlavičkou a existujícím zdrojem `.py` | Příští import se zapnutým zápisem bytecode. |

[Pravidla projektu](src/scan/projects.rs) vyžadují u celé navržené složky stáří alespoň sedm dní podle poslední změny. Kontrolují také index nadřazených repozitářů přes Git a viditelné používání přes `lsof` na Macu nebo seznam souvisejících procesů na Windows. Zjištěné používání, sledované soubory, neověřitelný index, neznámá struktura či neočekávaný odkaz návrh blokují. Přehled procesů je pouze okamžitý snímek. Celé `dist`, `build`, `target`, virtuální prostředí, instalace pnpm a Yarn zůstávají k prohlédnutí. Na iOS se nové kontroly závislé na desktopových nástrojích nespouštějí.

[Ověření npm](src/scan/projects/npm.rs) i při výběru vlastní složky čte příslušné archivy ze standardní uživatelské cache npm. Kontroluje SHA-512 podle zámku a porovnává jednotlivé soubory s archivem. Nic nestahuje, nerozbaluje na disk ani nespouští projektové skripty. Pokud se nabízí instalace, Úklid ponechá její zdrojovou cache. Chybějící archiv, vlastní úprava, další soubor, workspace nebo nepodporované instalační skripty mohou celý návrh vyřadit. Na Macu jsou přípustné jen přesně odpovídající interní odkazy v `.bin`. Na Windows se instalace s neověřenými spouštěči vynechávají.

## Analýza Homebrew na Macu

Po výchozím skenu otevři **Vývoj → Analýza → Homebrew · ruční instalace** nebo použij zkratku ze skupiny **Knihovny**. Zkratka ze skupiny **Závislosti** otevře druhý přehled s automaticky instalovanými balíčky a položkami neznámého původu.

- U každého balíčku uvidíš verzi, vlastní velikost všech instalovaných verzí dohromady, doporučení a případné odběratele. Ikona složky ukáže umístění ve Finderu.
- Rozbal **Závislosti** pro podrobnosti. **Přímá** znamená přímou vazbu podle Homebrew. **Další** zahrnuje nepřímé nebo blíže neurčené vazby. Uvnitř jednoho seznamu se každý balíček objeví jen jednou i při kruhové vazbě. Součty různých seznamů se mohou překrývat.
- [Skener Homebrew](src/inventory/brew.rs) čte místní `INSTALL_RECEIPT.json` ve standardních instalacích. Ruční původ určuje podle `installed_on_request`. U knihoven slučuje zaznamenané běhové vazby s vazbami aktuálně nainstalovaných závislostí. Při neúplných záznamech je doporučení omezené. U běžných casků měří pouze obsah Caskroom. Flutter na Apple Silicon používá velikost již změřeného SDK ve `share/flutter`.
- Po rozbalení **Projekty** uvidíš pro každý projekt nejsilnější nalezenou stopu. Ikona složky u ní ukáže zdroj ve Finderu. **Běžící proces** spojuje cestu programu z Homebrew s pracovní složkou uvnitř projektu v okamžiku skenu. **Načtená knihovna** označuje dynamickou knihovnu mapovanou takovým procesem. Pracovní složka sama neurčuje, proč uživatel proces spustil. **Cesta Homebrew** označuje odkaz v souboru, například v konfiguraci virtuálního prostředí. **Brewfile** je výslovný požadavek na balíček.
- **Shoda verze** porovnává jednoduché číselné verze. **Možné použití** vychází například z repozitáře Git, skriptu nebo manifestu. Pokud je nainstalováno víc verzí, stejný projekt se může objevit u několika z nich. Ani shoda, ani deklarace nezaručuje použití konkrétní instalace.
- [Hledání vazeb](src/inventory/usage.rs) čte místně vybrané soubory do 512 KiB v rozpoznaných projektech a domovský `Brewfile`. Přes `ps` hledá programy z Homebrew. Jen pro tyto procesy zjišťuje pomocí `lsof` pracovní složky a načtené knihovny. Při skenu nespouští skripty projektů ani Homebrew. Dynamické příkazy, jiné verze, služby a projekty mimo rozsah mohou skenu uniknout. **Prověřit** proto znamená, že je třeba ověřit využití ručně.

### Výběr více balíčků a odinstalace na macOS

1. V panelu **Homebrew · ruční instalace** zaškrtni požadované balíčky. Úklid nabízí samostatně odebratelné formule s doporučením **Prověřit**, jednou ověřenou binární verzí z `homebrew/core` a bez zjištěného použití. Při neúplných podkladech nebo chybě kontroly procesů výběr omezí. Casky, více verzí, připnuté instalace a balíčky chráněné vazbou na projekt zůstávají k nahlédnutí. V jednom kroku vybírej pouze z jedné instalace Homebrew.
2. **Společný odhad** se po každé změně přepočítá v paměti. Zobrazuje součet vlastních velikostí a nově nepotřebných závislostí. Knihovnu potřebnou pro dva balíčky započítá jednou až po výběru obou, pokud ji žádná další instalace ani projekt nepotřebuje. Osiřelé knihovny, které s výběrem nesouvisejí, zůstanou na místě.
3. Přes **Zkontrolovat výběr** projdi jména, verze a velikosti všech dotčených formulí včetně závislostí. **Zpět k výběru** umožní úpravy, **Zrušit výběr** odebere všechna zaškrtnutí. Ověř také služby, jiné účty a nástroje používané v terminálu. Výběr je oddělený od cache.
4. Až **Trvale odinstalovat** potvrdí celý seznam. Odinstalace se nedá vrátit z Koše. Úklid nejprve zapíše plán a provede nový výchozí sken, který může chvíli trvat. Změna výběru, verze, identity instalace, odhadu nebo seznamu závislostí vyžaduje nový souhlas. Kontrolují se také připnuté verze a knihovny načtené viditelnými procesy.
5. [Jádro](src/inventory/brew/removal.rs) ověří umístění Homebrew a Cellar. Spustí přímo `brew uninstall --formula` s potvrzenými jmény, vypnutým automatickým úklidem a bez vynucení nebo obcházení kontroly závislostí. Změny prostředí v posledním okamžiku nelze zcela vyloučit. Dávka se může dokončit částečně. Úklid zkontroluje stav každé verze, oznámí výsledek a obnoví sken. Nic dalšího automaticky neodinstaluje.

### Samostatný odhad

Úklid modeluje odebrání jedné ruční instalace včetně všech jejích verzí a následný úklid závislostí. K vlastní velikosti přičte pouze automaticky nainstalované formule, které tím postupně ztratí posledního odběratele. U položek **V odhadu** uvidíš započtenou velikost. Ostatní mají v rozbaleném seznamu uvedený důvod vynechání, například **Ruční instalace**, **Vazba na projekt** nebo **Další vazby**. Sdílené, připnuté, ručně instalované a běžící závislosti, vazby na projekty či domovský Brewfile, uzavřené cykly i dříve osiřelé balíčky zůstávají mimo součet.

Pokud balíček potřebuje jiná instalace, běží z něj proces nebo je připnutý, samostatná úspora se nezobrazí. Totéž platí při neúplném grafu, instalacích ze zdroje s neznámými závislostmi pro sestavení, nedostupném výpisu procesů a casku bez změřeného SDK. I u doporučení **Ponechat** můžeš vidět hypotetický výsledek pro případ, že používání nástroje ukončíš.

Jednotlivé odhady nesčítej. Vycházejí z naměřených bloků, skutečnou změnu volného místa ovlivní chování Homebrew, APFS, snímky a sdílená data. Úklid zohledňuje názvy přímo uvedené v dostupné proměnné `HOMEBREW_NO_CLEANUP_FORMULAE`. Úklid sám neurčuje, co správce balíčků při skutečném úklidu ponechá. Aktuálně osiřelé závislosti lze prověřit přes `brew autoremove --dry-run`. Formule Homebrew se odinstalují přes správce. Jejich odhady se nezapočítávají do úklidu cache.

## Analýza Dockeru, SDK a simulátorů

Každá položka má vlastní zdůvodnění. **Ponechat** označuje používaná data nebo možnou výchozí verzi. **Prověřit** vyžaduje ruční kontrolu před odebráním. **Nelze ověřit** znamená, že chybí spolehlivé údaje o využití. **Obnovitelná cache** označuje nesdílenou cache mimo použití podle Dockeru. Její obnova může vyžadovat nový build a stažení vstupů. Výběr SDK a zařízení má vlastní potvrzení. Stejně jako Docker a Homebrew se nezapočítává do částky u **Návrhů k úklidu**.

| Přehled | Co Úklid kontroluje |
| --- | --- |
| Obrazy Dockeru | Značky a ID, velikost včetně sdílených vrstev, nesdílenou část a počet kontejnerů včetně zastavených. I obraz bez kontejneru může být jedinou kopií sestavení. |
| Build cache | ID, typ, velikost, poslední použití a dostupné údaje o sdílení a využití záznamu. Samostatné buildery jsou mimo rozsah. |
| Verze SDK | Například Android platformy, Build Tools, NDK, CMake, systémové obrazy, Flutter, Rust, .NET, Node.js a Python ve známých umístěních. Starší verze porovnává s novějšími ve stejné skupině a s nalezenými deklaracemi projektů. |
| Emulátory Androidu | Složky AVD, API systémového obrazu, stáří adresáře a uživatelského disku včetně vrstvy qcow2, zámky a viditelné procesy emulátoru nebo QEMU. Před odebráním zálohuj data aplikací. |
| Simulátory Apple a jejich runtime | Na Macu přes `simctl` kontroluje dostupnost, vypnutí a poslední start, případně čas změny adresářů. Samostatně ukáže systémové obrazy a vazby na zařízení. Runtime může potřebovat i automatizace. |

Úklid považuje 90 dní bez známek změny za důvod ke kontrole simulátoru. Čas změny souborů je jen orientační. Projektové skripty se nespouštějí. [Analýza verzí](src/inventory.rs) čte místně vybrané konfigurační soubory do 512 KiB, například Gradle, `.nvmrc`, `.fvmrc`, `rust-toolchain.toml` a `global.json`. Dynamická nastavení, výchozí verze nástrojů, jiné účty nebo projekty mimo rozsah mohou závislost skrýt.

### Společný výběr SDK a simulátorů

1. Po výchozím skenu otevři **Vývoj → Analýza → Verze SDK**. Zaškrtni položky, přejdi na **Emulátory Androidu** nebo na Macu na **Simulátory Apple**. Výběr zůstává společný. **Odhad úspory** se přepočítá po každé změně. Na Macu vychází z přidělených bloků, na Windows z délky souborů. Řídké virtuální disky, snímky a sdílené bloky mohou skutečnou úsporu snížit.
2. Ukonči sestavení, aktivní terminály s danou verzí a ověř i výchozí verze nástrojů. Přes **Zkontrolovat výběr** projdi názvy, cesty a velikosti. Ikona složky otevře umístění. **Zpět k výběru** zachová položky a **Zrušit výběr** je odškrtne.
3. V potvrzení si u každé položky přečti způsob odebrání. **Do Koše** přesune celou verzi včetně místních balíčků. Místo se obvykle uvolní až po vysypání Koše. Úklid ho nevysypává. **Trvale odebrat** a odinstalace přes správce jsou nevratné. Zařízení ztratí aplikace, snímky i místní data. Před potvrzením si je zálohuj.
4. U smíšeného výběru uvidíš oba dílčí odhady a jedno společné potvrzení. [Jádro](src/inventory/sdk.rs) porovná potvrzené položky s novým inventářem, znovu kontroluje registrace a soubory a po každém kroku ověří výsledek. Při neshodě nebo chybě se zastaví. Již dokončené kroky nevrací. Nakonec obnoví sken.

| Výběr | Podmínky a způsob odebrání |
| --- | --- |
| Flutter | Do Koše lze přesunout číslovanou verzi [FVM](https://fvm.app/documentation/guides/basic-commands) v `~/fvm/versions` nebo `~/.fvm/versions`. Úklid ověří verzi v mezipaměti Flutteru, globální odkazy a připnutí včetně variant projektu. Samostatný Flutter a cask Homebrew zůstávají v přehledu. |
| Rust | [rustup](https://rust-lang.github.io/rustup/overrides.html) dostane příkaz `toolchain uninstall` s úplným názvem číslované verze pro místní platformu. Úklid vyžaduje standardní `~/.cargo/bin` a `~/.rustup`, novější instalaci a čitelné nastavení. Sleduje výchozí verzi a přepsání pro adresáře. Kanály stable, beta a nightly ponechá. |
| Node.js | Do Koše jde jedna verze [nvm](https://github.com/nvm-sh/nvm) v `~/.nvm/versions/node`. Na Windows se ověřuje [nvm-windows](https://github.com/coreybutler/nvm-windows) v `AppData/Local/nvm` či `AppData/Roaming/nvm` a jeho aktivní odkaz. Zkontroluj globální npm balíčky. |
| Python | Do Koše jde konkrétní verze [pyenv](https://github.com/pyenv/pyenv) v `~/.pyenv/versions` nebo [pyenv-win](https://github.com/pyenv-win/pyenv-win) v `~/.pyenv/pyenv-win/versions`. Úklid prověří výchozí verzi, odkazy a virtuální prostředí. Přesun neaktualizuje zástupce příkazů. Po změně může být potřeba `pyenv rehash`. |
| .NET | U [uživatelské instalace ze skriptu](https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-install-script) jde do Koše jen adresář konkrétního SDK pod `~/.dotnet/sdk` nebo `%LOCALAPPDATA%/Microsoft/dotnet/sdk`. [Sdílené runtime a hostitel](https://learn.microsoft.com/en-us/dotnet/core/install/remove-runtime-sdk-versions), systémové instalace a instalace Visual Studia zůstávají na místě. |
| Node.js a Python z Homebrew | Verze se zobrazí i v SDK bez druhého započtení místa. Na Macu lze přes Homebrew odinstalovat ověřenou starší ruční formuli s číslem verze, pokud není výchozí a projde kontrolou závislostí a projektů. Tento výběr zahrnuje pouze formuli. Pro odebrání včetně nesdílených závislostí použij přehled Homebrew. |
| Android SDK | Starší číselné verze platforem, Build Tools, NDK, CMake a zdrojů s odpovídající registrací a novější verzí ve stejné složce. Nalezená deklarace projektu, nečitelné nastavení nebo rozpoznaná dynamická verze výběr blokují. [sdkmanager](https://developer.android.com/tools/sdkmanager) dostane přesné ID a kořen SDK. |
| Android AVD | Vypnuté zařízení bez známek změn alespoň 90 dní. Úklid ověřuje registraci, soubory, zámky i procesy emulátoru. [avdmanager](https://developer.android.com/tools/avdmanager) odebere jen konkrétní zařízení. Jeho systémový obraz zůstane. |
| Apple CoreSimulator | Pouze na Macu. Úklid ověří vypnutí, stáří, cestu, úplné UUID a nepřítomnost párování. Příkaz `xcrun simctl delete` dostane vždy jediné UUID. Nedostupný runtime sám o sobě k odebrání nestačí. |

U [verzí nástrojů](src/inventory/sdk/versions.rs) skener kontroluje také `.tool-versions`, `.node-version`, vybraná pole `package.json`, `.python-version`, `pyvenv.cfg`, `pyproject.toml` a starší `fvm_config.json`. U některých rozsahů chrání celou řadu verzí. Neznámé výrazy mohou výběr zablokovat. Skener vidí jen prostředí předané aplikaci. Odkazy v jiných terminálech a nezpřístupněných projektech nemusí zachytit. Pokud systémový Koš změnu odmítne, Úklid nepřejde na trvalé mazání.

Android vyžaduje standardní uživatelské umístění SDK, Command-line Tools v `cmdline-tools/latest` a Javu z Android Studia ve standardní instalaci. Změněné cesty, nejasná registrace nebo neověřitelná data mohou výběr zablokovat. Na Macu se před odebráním ověřují viditelné otevřené soubory přes `lsof`, na Windows vybrané probíhající procesy přes `tasklist`. Kontrola nepokrývá každou aplikaci ani souběžné změny. Ostatní správci SDK, systémové obrazy a runtime Apple, iOS a sken jedné složky odebrání nenabízejí.

### Společný výběr obrazů a build cache

1. Po výchozím skenu otevři **Vývoj → Analýza → Obrazy Dockeru**. Zaškrtni obrazy a přepni na **Build cache**. Výběr se zachová v obou přehledech. Jednotlivé položky můžeš odškrtnout nebo použít **Zrušit výběr**.
2. Sleduj **Odhad v Dockeru**. [Jádro](src/inventory/docker.rs) odečítá sdílenou velikost a po postupném vyřazování vybraných obrazů si od enginu vyžádá [velikosti pro zbývající skupinu](https://github.com/moby/moby/blob/master/daemon/containerd/image_list.go). Sdílená vrstva se počítá až u posledního obrazu, který ji potřebuje. Pokud nelze ověřit přesnou množinu ID a velikosti, například u více obrazů bez značky nebo při pomalé odpovědi, Úklid vynechá neověřený přírůstek a označí neúplný odhad.
3. U build cache Úklid zohledňuje navazující záznamy. Při neúplném výběru vypíše vazbu a potvrzení zablokuje. Používané, sdílené, interní a neznámé záznamy ponechá. U připojené cache `exec.cachemount` zkontroluj, zda data lze obnovit. Pokud nelze přiřadit sdílenou cache ke konkrétním obrazům, odhad ukáže rozpětí podle možného překryvu.
4. Přes **Zkontrolovat výběr** projdi názvy, úplná ID a velikosti. **Zpět k výběru** zachová zaškrtnutí. Až **Trvale odebrat** spustí nevratnou operaci bez Koše. Zkontroluj, že případné místní sestavení lze nahradit.
5. Úklid znovu ověří kontext, identitu enginu, inventář a vazby na kontejnery. Změna před zahájením vyžaduje nový výběr. Pro cache vytvoří jediný [filtr na přesná ID](https://github.com/moby/moby/blob/v28.5.1/builder/builder-next/builder.go#L639-L667) bez plošného úklidu. Obrazy odebírá po jednom podle úplného ID bez vynucení a bez úklidu rodičů. Při neshodě nebo chybě další kroky zastaví. Operace může proběhnout částečně. Nakonec ověří chybějící ID, ohlásí výsledek a obnoví sken.

Výběr vyžaduje ověřitelný místní Docker Engine 27 nebo novější s API 1.47, dostupný v kontextu Docker CLI přes unixový socket na Macu nebo pojmenovanou rouru na Windows. Obrazy s více značkami, rodiče dalších obrazů a obrazy potřebné pro běžící nebo zastavené kontejnery nelze vybrat. Úklid nemaže kontejnery, svazky, sítě ani soubory virtuálního disku. Samostatné buildery, vzdálené kontexty přes TCP nebo SSH, iOS a sken jedné složky jsou mimo rozsah. Úspora uvnitř Dockeru se nemusí projevit stejnou změnou volného místa na počítači.

## Co se počítá

| Platforma | Výchozí rozsah | Měření |
| --- | --- | --- |
| macOS 13+ | Domovská složka, /Applications a existující /opt/homebrew, /usr/local/Cellar, /usr/local/Caskroom a /usr/local/share/dotnet/sdk | Alokované bloky, pevné odkazy jen jednou |
| Windows 10 2004+ x64 | Profil uživatele a dostupné složky Program Files | Logické velikosti, pevné odkazy se mohou započíst vícekrát |
| iOS 16+ | Pouze složka vybraná přes [systémový dialog Soubory](https://developer.apple.com/documentation/uikit/providing-access-to-directories) | Alokované bloky dostupných souborů |

Výběr vlastní složky nahrazuje výchozí rozsah. Na iOS nelze procházet data jiných aplikací bez zpřístupnění ve výběru složky. Možnost přesunu do Koše závisí na poskytovateli souborů.

Každá započtená položka patří do jedné kategorie. Kontext složky má přednost před příponou. ZIP ve Stažených je ve Stažených, obsah rozpoznaného projektu včetně dokumentace a vývojářské cache patří do Vývoje. Aplikace, knihovny Fotek a některé vývojářské adresáře se zobrazují jako celek. Mezi vynechané položky patří odkazy, Koš, nedostupné cesty, vybrané cloudové zástupné soubory a příliš hluboké stromy. Skener nevyžaduje zvýšená oprávnění. Výsledek nemusí odpovídat celkové obsazenosti disku. Na odhad mají vliv také sdílené bloky APFS, komprese, stav běžících aplikací a snímky svazku.

## Jak vznikají návrhy úklidu cache

Z místního projektového deníku `uklid.jsonl` vycházejí například pravidla pro Homebrew, pnpm, VS Code a Next.js. Deník se nesdílí v Gitu, za běhu se neimportuje ani nepřibaluje k aplikaci. Přesné cesty a přípustné tvary položek určuje [src/rules.rs](src/rules.rs).

- Homebrew downloads, npm _cacache, pip http-v2, metadata pnpm, instalační cache VS Code a archivy Composeru se posuzují jen ve známých cestách uživatele.
- U Next.js musí existovat package.json v rámci skenu a odpovídající struktura generovaných balíků Webpacku. Turbopack se jen započítá.
- Celý kandidát musí být nejméně 7 dní beze změny podle metadat. Neznámá struktura, chyba čtení, odkaz nebo zámek návrh vyřadí. Změny mezi poslední kontrolou a samotným přesunem nelze zcela vyloučit.
- Git, kořeny projektů, dokumenty a osobní soubory jsou mimo návrhy úklidu. Pro ověřené výstupy projektů platí pravidla výše. SDK a Docker mají samostatné potvrzení. Objem celé kategorie Cache může návrhy výrazně převyšovat.
- Po potvrzení dostane jádro jednorázová ID. Znovu načte metadata, porovná je s výsledkem skenu a předá ověřené cesty systému. Apple používá FileManager.trashItem, Windows [IFileOperation](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags) s kontrolou před přesunem na místním pevném disku. Kód nevolá náhradní trvalé mazání. Po úklidu může být nutné balíčky znovu stáhnout nebo obnovit cache sestavením projektu.

## Místní deník

GUI připisuje anonymizované záznamy JSONL o skenech, potvrzeném plánu, výsledku a kontrole. Ukládá objemy, počty a názvy pravidel. Identifikátor běhu spojuje související události. Volné místo na svazku se měří zvlášť od odhadu. Pokud nelze zapsat plán, aplikace úklid nespustí. U SDK ukládá počty balíčků a zařízení, odhad včetně samostatného objemu pro Koš a počet ověřených odebrání bez jmen a cest. U Dockeru zaznamená počty obrazů a záznamů cache, odhad, možný překryv a ověřený počet odebraných položek. Případný údaj Dockeru o uvolněné cache vede samostatně. Názvy obrazů ani ID neukládá. U odinstalací Homebrew se zaznamenávají počty balíčků a závislostí, odhad a výsledek kontroly bez názvů projektů a cest.

- macOS — `~/Library/Application Support/Uklid/uklid.jsonl`
- Windows — `%LOCALAPPDATA%\Uklid\uklid.jsonl`
- iOS — `Library/Application Support/Uklid/uklid.jsonl` v kontejneru aplikace

## Sestavení

Příkazy spouštěj v kořeni projektu. Pro jádro je potřeba Rust s Cargo, při vývoji byl použit Rust 1.92. První sestavení stahuje závislosti podle Cargo.lock. Adresář target obsahuje pouze vývojové výstupy, lokální nástroje a cache potřebné pro sestavení.

### macOS a příkazový řádek

Použij Xcode s podporou Swift 6. Skript připraví lokálně podepsaný balíček pro architekturu počítače. Pro další distribuci je potřeba podpis vývojáře a notarizace.

```sh
bash apple/build.sh macos
open build/Úklid.app
```

Výběr a filtrování na ukázkových datech ověříš po sestavení bez spuštění skenu.

```sh
xcrun --sdk macosx swiftc -swift-version 6 -parse-as-library -import-objc-header apple/Uklid.h \
    apple/Storage.swift apple/Audit.swift tests/Suggestions.swift target/release/libuklid.a -o target/suggestions-test
target/suggestions-test
```

Pokud macOS při `open` vrátí chybu −10810, přímo z kořene projektu lze místní sestavení spustit příkazem `./build/Úklid.app/Contents/MacOS/Úklid`.

Samostatný příkazový řádek vypisuje anonymní souhrn JSON. Pole `development.groups` obsahuje název typu, velikost v bajtech, odhad úklidu v bajtech a počet položek. Pole `development.projects` uvádí pro každý projekt velikost a odhad v bajtech bez názvu a cesty. CLI je pouze pro čtení, bez akcí úklidu a bez zápisu do aplikačního deníku.

```sh
cargo build --release --locked
target/release/uklid
target/release/uklid "$HOME/Downloads"
```

Příkaz `target/release/uklid --inventory` vypíše podrobné přehledy jako JSON. Obsahuje i místní názvy obrazů, zařízení, balíčků, vazby Homebrew a cesty k instalacím, projektům a zdrojům důkazů. V poli `brew.projects` je jeden záznam na projekt. `brew.estimated_bytes` je samostatný odhad včetně závislostí označených `exclusive`. Hodnota `null` znamená, že odhad není k dispozici. Před sdílením výstup anonymizuj. Běžný souhrn v `development.inventory` a místní deník GUI obsahují z těchto přehledů jen názvy sekcí a počty řádků.

### iOS a simulátor na Apple Silicon

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
bash apple/build.sh ios
bash apple/build.sh simulator
open apple/Uklid.xcodeproj
```

Skripty vytvoří také statické knihovny pro Xcode. Po změně Rustu zopakuj sestavení příslušné platformy. V Xcode zvol cíl Úklid a zařízení. Pro fyzický telefon nastav vlastní tým v Signing & Capabilities a jedinečný Bundle Identifier. Balíček v build/ios je bez vývojářského podpisu. Pro běžící simulátor lze použít `xcrun simctl install booted build/simulator/Úklid.app`.

### Windows

Použij **x64 Native Tools Command Prompt for VS 2022** s MSVC, Windows SDK, Rustem MSVC, .NET 8 SDK a Windows App Runtime 1.8. Aplikace je nebalená a využívá sdílený runtime. Projekt používá [Windows App SDK](https://www.nuget.org/packages/Microsoft.WindowsAppSDK/1.8.251106002) a [Windows SDK BuildTools](https://www.nuget.org/packages/Microsoft.Windows.SDK.BuildTools/10.0.26100.4948).

```bat
rustup target add x86_64-pc-windows-msvc
dotnet build windows\Uklid.csproj -c Release -p:Platform=x64
```

Spusť Úklid.exe z výstupní složky sestavení vedle uklid_core.dll a složky art s ilustracemi. MSBuild volá [native.cmd](windows/native.cmd), který sestaví Rust jako statickou knihovnu a připojí malou vrstvu C++ pro systémový Koš. WinUI 3 v C# komunikuje s jádrem přes rozhraní C.

### Rozsah ověření této verze

Při sestavení pro Apple musí název spustitelného souboru používat rozložený zápis písmene Ú (Unicode NFD). Podpis balíčků ze skriptu ověříš příkazem `codesign --verify --strict --deep --verbose=2 build/Úklid.app build/simulator/Úklid.app`.

Nové rozhraní macOS prošlo kontrolou na ukázkových datech ve světlém i tmavém vzhledu. Ověření zahrnulo vyhledávání, výběr, filtry, přechod do projektů a analýzy, kontrolu před úklidem i její zrušení. U změn WinUI 3 proběhla statická kontrola C# a XAML. Následující záznamy o práci se skutečnými daty se vztahují k předchozím sestavením.

Na Macu s Apple Silicon se sestavil balíček pro macOS, CLI, balíček pro simulátor a nepodepsaná aplikace iOS včetně sestavení přes Xcode. Sken CLI i macOS aplikace proběhl na skutečných datech. V rozhraní macOS byla ověřena cesta Vývoj → Analýza, nabídka sekcí a řádky obrazů Dockeru. Ověření společného výběru zahrnovalo přepnutí na build cache, kontrolu úplných ID a velikostí před potvrzením, návrat i zrušení výběru. Místní Docker neobsahoval záznamy build cache a CoreSimulator neobsahoval zařízení ani runtime. Pro Windows x64 se přeložilo jádro Rustu. Sestavení WinUI 3 a vrstvy C++ na Windows, skutečný přesun do Koše, odinstalaci Homebrew a odebrání z živého Dockeru zbývá ověřit. Náhledy všech 15 kombinací čtyř dostupných obrazů souhlasily s kontrolním výpočtem. Simulace v paměti ověřila vazby v cache pro `Parents` i [variantu s úvodní mezerou v Moby](https://github.com/moby/moby/blob/v28.5.1/api/types/build/cache.go#L15-L16), změnu stavu a částečný výsledek. Všechny kombinace čtyř nabízených formulí prošly porovnáním náhledu s nezávislým výpočtem podle účtenek a velikostí na disku.

**SDK a simulátory.** Na macOS souhlasilo všech sedm neprázdných výběrů ze dvou verzí Android Build Tools a jednoho emulátoru s nezávislým součtem přidělených bloků. V aplikaci jsme ověřili průběžný přepočet při přepínání přehledů, cesty a varování před ztrátou dat, návrat z potvrzení i zrušení výběru ve všech třech řádcích.

Správci Androidu potvrdili registrace a cesty. Samotné odebrání jsme pouze simulovali. Změna velikosti položky zastavila simulaci před prvním krokem a chyba druhého kroku zabránila třetímu. Skutečnou úsporu po odebrání ani postup na registrovaném simulátoru Apple jsme neověřili.

**Verze vývojových nástrojů.** V izolovaném prostředí na Macu prošlo všech 31 neprázdných kombinací po jedné verzi Flutteru, Rustu, Node.js, Pythonu a .NET. Celkový odhad i podíl Koše souhlasily s nezávislým měřením. Simulace ověřila připnutí v projektech, ochranu výchozích verzí, otevřený soubor v cestě s diakritikou a zastavení po změně či chybě. Spuštění odinstalace i přesun do Koše nahradila kontrola argumentů.

**Projektové výstupy.** Na Macu prošlo všech sedm neprázdných kombinací tří testovacích projektů s pěti ověřenými složkami. Kontrola odmítla i upravený balíček se zachovanou délkou a starým časem, poškozený archiv, sledovaný soubor, otevřený soubor a opakované nebo zastaralé ID. V samostatném náhledu SwiftUI se dvěma stejně pojmenovanými projekty prošlo potvrzovací zobrazení, návrat, částečný výběr i zachování cache mimo projekty. Živá data ověřil sken CLI. V aplikaci může sken čekat na rozhodnutí o přístupu k souborům v macOS. Přesun do Koše a běh WinUI 3 na Windows zůstaly bez praktické zkoušky.
