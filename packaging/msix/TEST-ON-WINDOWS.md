# Testing the Store package on a Windows PC

For whoever runs the test on Windows, a person or an assistant working for the owner. It needs no Microsoft
Store account. The goal is to learn whether the program works when it runs as a package, and to take the
screenshots for the Store listing.

Background: `docs/specs/microsoft-store.md`. Listing texts: `packaging/msix/store-listing.md`.

## Rules

- Do not upload anything to the Microsoft Store and do not touch Partner Center. That is the owner's step.
- Do not switch Smart App Control off, and do not change any other security setting. If it blocks the
  test, write that down and stop (see "Smart App Control" below).
- The PC may hold the owner's real labels and settings in `%APPDATA%\medene-nalepke`. Back that folder up
  before anything else and never delete it.
- Screenshots go into a public Store listing: use made-up beekeeper data in them, never real names,
  addresses or registration numbers.
- Printing on a real printer uses paper and label sheets: ask the owner before each real print.
- Fix nothing in the code here. Write down what you saw; fixes are made on the branch by the owner's side.
- Post nothing to GitHub unless the owner asks. The result is the report file at the end.

## What you need

- Windows 10 version 2004 or later, or Windows 11, 64-bit.
- Developer Mode switched on by the owner: Settings > System > For developers > Developer Mode.
  It is required: without it `Add-AppxPackage -Register` fails with 0x80073CFF "you need either a Windows
  developer license or a sideloading-enabled system" (tried 2027-01-02 on Windows 11 Pro 25H2).
- The test package `medene-nalepke-<version>.msix`, from the newest successful run of the workflow
  "Store package". Either:
  - in a browser: the pull request "Microsoft Store package for Windows" > Checks > Store package >
    Artifacts, download and unzip; or
  - with the GitHub CLI, signed in:
    ```powershell
    $run = gh run list --repo mstumberger/medene-nalepke --workflow "Store package" --status success --limit 1 --json databaseId --jq ".[0].databaseId"
    gh run download $run --repo mstumberger/medene-nalepke --dir C:\mn-test\download
    ```
  Artifacts are deleted by GitHub after 90 days; if none is left, tell the owner.

This package carries a TEST identity (`MedeneNalepke.Test`) and is unsigned. It is for this test only.

## 1. Write down the state of the PC

```powershell
winver                                   # Windows version and build
Get-MpComputerStatus | Select-Object SmartAppControlState    # On, Evaluation or Off
Test-Path "$env:APPDATA\medene-nalepke"  # is there data from the downloaded .exe?
```

If the data folder exists, back it up:

```powershell
Copy-Item "$env:APPDATA\medene-nalepke" "C:\mn-test\backup-appdata" -Recurse
```

## 2. Install the package for the current user

An `.msix` is a zip file. Unpack it and register the unpacked folder:

```powershell
Copy-Item C:\mn-test\download\*\medene-nalepke-*.msix C:\mn-test\package.zip
Expand-Archive C:\mn-test\package.zip C:\mn-test\unpacked
Add-AppxPackage -Register C:\mn-test\unpacked\AppxManifest.xml
Get-AppxPackage -Name MedeneNalepke.Test | Select-Object Name, Version, PackageFamilyName, InstallLocation
```

Write down the `PackageFamilyName`. If `Add-AppxPackage` fails, copy the whole error text into the report,
with the lines it points to in the event log (`Get-AppPackageLog -ActivityID <id>`), and stop.

Start it from the Start menu ("Medene nalepke"), or:

```powershell
$family = (Get-AppxPackage -Name MedeneNalepke.Test).PackageFamilyName
Start-Process "shell:AppsFolder\$family!MedeneNalepke"
```

### Smart App Control

The program file inside this test package is unsigned. If `SmartAppControlState` is `On`, Windows will
probably refuse to start it, exactly as it refuses the downloaded `.exe`. That is expected and is not a
defect of the package: only the version that Microsoft signs for the Store can answer that question.
Write down the exact message, do not switch anything off, and do the rest of this test on a PC where the
state is `Off` or `Evaluation`.

## 3. Checks

For each: what you did, what you saw, passed or failed. A screenshot for every failure.

| # | Check | Expected |
|---|---|---|
| 1 | The program starts from the Start menu | Window "Medene nalepke" opens; Start menu and taskbar show the honey icon, not a blank tile |
| 2 | "O programu..." in the menu "Več" | The line "Posodobitve prinaša Microsoft Store." and NO controls for checking or installing new versions |
| 3 | No network | While the program starts and runs for a minute it makes no connection (Resource Monitor > Network, or `Get-NetTCPConnection -OwningProcess <pid>` returns nothing) |
| 4 | First run, on a PC without old data | The first-run guide appears; after finishing it, close and start again: the entered data is still there |
| 5 | Where the files are | List both `"$env:APPDATA\medene-nalepke"` and `"$env:LOCALAPPDATA\Packages\<PackageFamilyName>\LocalCache\Roaming\medene-nalepke"` with `Get-ChildItem -Recurse` and put both lists in the report |
| 6 | "Odpri mapo z dnevnikom" in the menu "Več" | Explorer opens a folder that really contains the files from check 5, not an empty or missing one |
| 7 | Old data, on a PC that had the downloaded .exe | Designs, settings and own pictures from before are shown. Change one setting and save one design, restart: both are kept. Then list both folders again (check 5) and note where the changed files are |
| 8 | Save and open dialogs | Export a label as PDF to Documents, and import a picture from Pictures: the Windows dialogs open and the files are written and read |
| 9 | Printer list and driver dialog | The installed printers are listed; the printer properties button opens the driver's own dialog |
| 10 | Print to "Microsoft Print to PDF" | A PDF is produced; the labels are in the right place and size |
| 11 | Print on a real printer, after the owner says yes | A sheet is printed at real size, as with the downloaded .exe |
| 12 | Saved-file folder and the link buttons in About | The folder opens in Explorer; links open in the browser |
| 13 | Start the program a second time, and after a restart of Windows | It starts both times |

## 4. Screenshots for the Store listing

From the packaged program, with made-up data. PNG, window at least 1366 x 768 (larger is fine), the whole
window with its title bar, nothing else of the desktop in the picture. Save them to
`C:\mn-test\screenshots\` as `1-galerija.png` and so on:

1. Design gallery
2. Data entry with the preview
3. Editor with a round label
4. Print screen with a filled sheet
5. Calibration
6. "Kaj mora biti na nalepki"

## 5. Remove the test package

```powershell
Get-AppxPackage -Name MedeneNalepke.Test | Remove-AppxPackage
```

Then look again at both folders from check 5 and write down what is left. If the owner's old data was on
this PC, compare `%APPDATA%\medene-nalepke` with the backup from step 1 and say whether anything is missing
or changed. Restore from the backup only if the owner asks.

Keep `C:\mn-test\backup-appdata` until the owner says it can go. Delete `C:\mn-test\unpacked`,
`package.zip` and `download`.

## 6. Report

Write `C:\mn-test\report.md` and give it, with the screenshots, to the owner:

- PC: Windows version and build, Smart App Control state, Developer Mode on or off, old data present or not.
- Package: version, PackageFamilyName, the run it came from.
- The table from step 3 with passed, failed or not done for every row, and why for each "not done".
- The two folder listings, before and after.
- What was left after removing the package.
- Every error message, word for word.
- What was NOT tested.
