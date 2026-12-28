# Úklid · předání vývoje

Stav k 28. 12. 2026. Pro další práci klonuj `main`. [Vydání v0.1.0](https://github.com/piiiiiiiiiita/uklid/releases/tag/v0.1.0) zachycuje commit [4107a53](https://github.com/piiiiiiiiiita/uklid/commit/4107a53494cfacc99a684e36cc31c6d5080f753a). Novější změny hlavní větve jsou popsané níže.

## Jak pokračovat

```sh
git clone https://github.com/piiiiiiiiiita/uklid.git
cd uklid
git status --short --branch
git switch -c update/dalsi-verze
```

Na Macu použij Xcode se Swift 6 a Rust s Cargo. Pokud příkaz `cargo` chybí v PATH, ale správce rustup už má stabilní nástroje pro Apple Silicon, přidej pro aktuální terminál `export PATH="$HOME/.cargo/bin:$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"`.

```sh
cargo test --locked
bash apple/build.sh macos
codesign --verify --strict --deep build/Úklid.app
xcrun --sdk macosx swiftc -swift-version 6 -parse-as-library -import-objc-header apple/Uklid.h \
  apple/Storage.swift apple/Audit.swift tests/Suggestions.swift target/release/libuklid.a -o target/suggestions-test
target/suggestions-test
```

Příkaz `open build/Úklid.app` spustí rozhraní a výchozí sken. Kontrolu spuštění lze udělat bez potvrzení jakéhokoli úklidu. [README](README.md#sestavení) obsahuje také postup pro Windows, iOS a CLI. Projekt nepotřebuje původní složky `target/`, `build/`, soukromé reporty ani deník z vývojového počítače.

## Co obsahuje v0.1.0

- Sdílené jádro v Rustu provádí sken a ověřuje návrhy. Pravidla jsou v [src/rules.rs](src/rules.rs), předání dat do GUI v [src/bridge.rs](src/bridge.rs). SwiftUI používá [apple/Storage.swift](apple/Storage.swift) a WinUI [windows/Engine.cs](windows/Engine.cs).
- Větev `windows/app-icons` byla sloučena do `main`. Značka tří fialových vrstev má zdroj v [art/AppIcon.svg](art/AppIcon.svg). Mac používá ICNS s deseti obrázky až do 1024 px. Windows používá průhledný ICO v patnácti velikostech od 16 do 256 px. Při změně SVG aktualizuj také oba binární soubory.
- Ikona EXE pochází z `ApplicationIcon`. Okno používá `AppWindow.SetIcon` a soubor `art/AppIcon.ico` vedle spustitelného souboru. Pro start je důležitý i `resources.pri`. Při skenu se vypínají jednotlivá tlačítka. Verze EXE je sjednocená s macOS a Rustem.
- Oba distribuční ZIPy pocházejí z [běhu na main](https://github.com/piiiiiiiiiita/uklid/actions/runs/52290972076). Windows x64 obsahuje .NET a Windows App SDK. Rozbal celý archiv. Po opakování úlohy macOS nahradil balíček z tohoto commitu původní ZIP. Mac vyžaduje Apple Silicon a macOS 13+. Má místní podpis bez notarizace, Windows EXE nemá podpis vydavatele.

| Soubor vydání | SHA-256 |
| --- | --- |
| [Uklid-macOS-arm64.zip](https://github.com/piiiiiiiiiita/uklid/releases/download/v0.1.0/Uklid-macOS-arm64.zip) | `918cefbc3591dc99d6f87e4ccc86cb9a0a5768b2a88b785bcacaf18d28474fdf` |
| [Uklid-Windows-x64.zip](https://github.com/piiiiiiiiiita/uklid/releases/download/v0.1.0/Uklid-Windows-x64.zip) | `ed9a2a740a1f955cae923e5dd4133f9dd4f9cb274412631a699f3d60ebeea611` |

## Změny po vydání

Při běžném ukončení poslední instance na macOS aplikace odstraní vlastní grafickou cache Metal pod `local.uklid.app`. Nadřazenou složku odstraní jen prázdnou. Při pádu nebo vynuceném ukončení se obsluha nemusí zavolat. Volba vzhledu a anonymizovaný [aplikační deník](README.md#místní-deník) se zachovávají. Archiv v0.1.0 tuto pozdější změnu neobsahuje.

Pro kontrolu spusť sestavenou aplikaci, ukonči ji přes ⌘Q a ověř, že neběží. V terminálu poté zkontroluj jen její adresáře.

```sh
cache="$(getconf DARWIN_USER_CACHE_DIR)local.uklid.app"
test ! -e "$cache/com.apple.metal" && test ! -e "$cache/com.apple.metalfe"
```

Projektový `uklid.jsonl` je soukromá evidence práce na konkrétním Macu. Při úklidu zaznamenej předchozí stav, plán, rozsah oprávnění, výsledek a kontrolu. Nepublikuj osobní cesty, přístupové údaje, inventáře ani výpisy skenů.

## Kontrola před dalším vydáním

1. Při změně verze sjednoť `Cargo.toml`, `Cargo.lock`, `apple/Info.plist` a `windows/Uklid.csproj`. Zkontroluj i číslo sestavení Apple. Spusť výše uvedené testy.
2. V [GitHub Actions](.github/workflows/build.yml) zkontroluj oba běhy pro stejný commit. Pokud GitHub nepřidělí Mac, zopakuj dotčenou úlohu. Samotné dokončení kompilace nepotvrzuje spuštění.
3. [Windows test](windows/verify-icons.ps1) spustí aplikaci na dočasné ploše GitHubu. Stáhni ZIP pro Windows do `build/` a obsah artefaktu `Uklid-Windows-icons` rozbal do `build/icons/`. Na Macu spusť následující kontroly.

```sh
python3 tests/windows_icons.py build/Uklid-Windows-x64.zip
mkdir -p target
xcrun swiftc -O tests/WindowsTaskbar.swift -o target/check-taskbar
target/check-taskbar build/icons
```

   Porovnej také `before.png` s `taskbar.png` a ikonu `exe.png` s `window-0.png` a `window-1.png`. U verze 0.1.0 odpovídalo všech 15 ikon v EXE zdrojovému ICO. Na hlavním panelu se po spuštění objevila ikona o velikosti 24 px. Porovnání pixelů počítá se současným fialovým logem.

4. K nové značce připoj oba ověřené ZIPy ze stejného commitu. Po zveřejnění stáhni soubory bez přihlášení a porovnej SHA-256 s artefakty. Aktualizuj tento soubor.
