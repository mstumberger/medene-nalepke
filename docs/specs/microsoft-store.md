# Microsoft Store package

## Why

Smart App Control on new Windows 11 computers blocks the unsigned `medene-nalepke.exe` and offers no way
to run it anyway. An MSIX package published through the Microsoft Store is signed by Microsoft. The GitHub
release with the `.exe` stays as it is, beside the Store version.

Whether Smart App Control accepts the unsigned `.exe` inside a signed package is not stated in Microsoft's
documentation. The test on a computer with Smart App Control on decides it (see "Tested by hand").

## The Store build

Cargo feature `store`, off by default. Only the Windows Store package is built with it.

| | GitHub `.exe` | Store package |
|---|---|---|
| Updates | the program checks, downloads and replaces itself | the Microsoft Store; the program has no update engine |
| Network | at most one check a day, can be switched off | the program makes no request by itself |
| "O programu" | updater controls | one line: "Posodobitve prinaša Microsoft Store." |
| Data folder | `%APPDATA%\medene-nalepke\config` | the same path; Windows redirects new files (below) |
| Install | copy the file | from the Store |

Links that the user clicks (source code, licence, support) still open in the browser.

### No update engine

`Engine::real()` returns `None` and `run_engine` drops any engine it is given, so no check is scheduled and
nothing is downloaded. The saved update settings stay in `config.toml` untouched.

### Data folder

Inside the package Windows puts new files under `AppData` in a private folder of the package and changes
files that already exist there in place. A user of the GitHub `.exe` therefore keeps their designs and
settings. Uninstalling the Store app removes the private files.

Explorer runs outside the package and does not see the private folder. "Odpri mapo" therefore opens, for a
folder under `%APPDATA%`,
`%LOCALAPPDATA%\Packages\<PackageFamilyName>\LocalCache\Roaming\<the same rest of the path>` when that folder
exists, and the normal path otherwise. Other folders (for example one the user chose for a PDF) are opened
as they are. The package family name comes from `GetCurrentPackageFamilyName`; outside a package there is
none.

Known limit: a user who had the GitHub `.exe` can have old files in the normal folder and new files in the
private one. "Odpri mapo" shows the private one when it exists. The hand test has to show what is in which.

When Windows gives no home folder at all, the Store build uses `%LOCALAPPDATA%\medene-nalepke` instead of a
folder relative to the working directory.

## Package files

- `packaging/msix/AppxManifest.xml`: template with `@NAME@`, `@PUBLISHER@`, `@PUBLISHER_DISPLAY@` and
  `@VERSION@`. `x64`, language `sl-SI`, `MinVersion` 10.0.19041.0, capability `runFullTrust`.
- `packaging/msix/build-msix.ps1 -Version X.Y.Z -Exe <path> -Out <file>`: fills the template, copies the
  program, `LICENSE`, the font licences and the logos into a temporary folder, makes `resources.pri` with
  `makepri` (needed for the scaled logo files) and packs with `MakeAppx`. It does not sign. The identity
  comes from the environment variables `STORE_IDENTITY_NAME`, `STORE_PUBLISHER`, `STORE_PUBLISHER_DISPLAY`.
- Version: `X.Y.Z` becomes `X.Y.Z.0`. A first part of 0 is refused.
- `packaging/msix/Assets/`: logos made from `assets/icon.svg` by `cargo run --example ikone`; committed.

## How a release reaches the Store

1. Once: register the company account, reserve the name, copy the three identity values from Partner Center
   (Product identity) into the repository variables of the same names as above.
2. Run the Release workflow. Its job `windows-store` builds with `--features store` and produces the
   workflow artifact `medene-nalepke-<version>.msix`. Without the variables the job only prints a notice.
3. Upload the `.msix` in Partner Center and submit. Certification takes up to three business days.

The `.msix` is not attached to the GitHub release: it is unsigned there and would be blocked as well.

## Tested

Automatically (Linux, with and without the feature): no update engine in the Store build, the folder
choices, the manifest template filled with sample values, the version mapping.

Not tested by automated tests: everything on Windows, including `build-msix.ps1`, `makepri`, `MakeAppx`
and the workflow job.

## Tested by hand, on a Windows computer with Smart App Control on

1. Developer Mode install of the unpacked package: starts, prints on a real printer, the printer driver
   dialog opens, save and open dialogs work, "Odpri mapo" opens the folder that holds the files, "O programu"
   shows no updater, the icons look right.
2. With an existing data folder of the GitHub `.exe`: designs and settings are there, a change survives a
   restart.
3. Store install from a hidden listing (link only): installs and starts with Smart App Control on.
4. Uninstall: note what happens to the data and write it in the user guide.
