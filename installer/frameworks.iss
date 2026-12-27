; The installer of Frameworks. Inno Setup is the one part of Frameworks that is not
; Rust: the owner allowed it for the installer alone. What this computer lacks is
; asked of the editor itself (`editor requirements`), so there is one check and it
; is written in Rust. Build it with `cargo xtask installer`.
;
; Running it again repairs or upgrades: only what is missing is downloaded. Each
; requirement it installs is written to installed.txt, which the uninstaller reads.

#ifndef Version
  #error Build the installer with: cargo xtask installer
#endif

#define Toolchain "1.100.1-x86_64-pc-windows-msvc"
#define Rustup "1.29.4"
#define RustupHash "0dc87b5146cae6cc2f7dd73ba0c44d5937cdbb50b3937d6a5bb3b9a8f303876b"
#define Engine "4.8-stable"
#define EngineHash "a7e86c1dcbf8a1846f5f26c3d35a2bdd222459b5fc74c52f13f4422941e38001"
#define Workload "Microsoft.VisualStudio.Workload.VCTools"

[Setup]
AppId={{6B1C8E7A-2F4D-4B9A-9C3E-5A7D1E0F8B21}
AppName=Frameworks
AppVersion={#Version}
AppPublisher=Malinicity
AppPublisherURL=https://github.com/Malinicity/Frameworks
DefaultDirName={localappdata}\Programs\Frameworks
DisableProgramGroupPage=yes
; Frameworks goes to the user's own folder. Only the build tools ask for more.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
LicenseFile=..\LICENSE
WizardStyle=modern dark
ArchiveExtraction=full
Compression=lzma2
SolidCompression=yes
OutputDir={#Output}
OutputBaseFilename=FrameworksSetup-{#Version}
UninstallDisplayName=Frameworks
UninstallDisplayIcon={app}\editor.exe

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Package}\editor.exe"; Flags: dontcopy
Source: "{#Package}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
; The requirements, from their makers, and only when they are missing.
Source: "https://static.rust-lang.org/rustup/archive/{#Rustup}/x86_64-pc-windows-msvc/rustup-init.exe"; \
  DestName: "rustup-init.exe"; DestDir: "{tmp}"; ExternalSize: 12873728; Hash: "{#RustupHash}"; \
  Flags: external download ignoreversion; Check: Wants('rustup')
; Microsoft renews this file, so it has no fixed hash: it is signed by them.
Source: "https://aka.ms/vs/17/release/vs_buildtools.exe"; \
  DestName: "vs_buildtools.exe"; DestDir: "{tmp}"; ExternalSize: 4472384; \
  Flags: external download ignoreversion; Check: Wants('msvc')
Source: "https://github.com/godotengine/godot/releases/download/{#Engine}/Godot_v{#Engine}_win64.exe.zip"; \
  DestName: "godot.zip"; DestDir: "{app}\godot"; ExternalSize: 70001334; Hash: "{#EngineHash}"; \
  Flags: external download extractarchive ignoreversion recursesubdirs; Check: Wants('godot')

[UninstallDelete]
Type: filesandordirs; Name: "{app}\godot"

[Icons]
Name: "{autoprograms}\Frameworks"; Filename: "{app}\launch.exe"
Name: "{autodesktop}\Frameworks"; Filename: "{app}\launch.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\launch.exe"; Description: "{cm:LaunchProgram,Frameworks}"; \
  Flags: nowait postinstall skipifsilent

[Code]
var
  Page: TWizardPage;
  Memo: TNewMemo;
  Accept: TNewCheckBox;
  { The report of the editor, and the folder it was asked about. }
  Report, Asked: String;
  Reboot: Boolean;

procedure Look;
var
  Held: String;
  Told: AnsiString;
  Code: Integer;
begin
  if Asked = WizardDirValue then
    exit;
  ExtractTemporaryFile('editor.exe');
  Held := ExpandConstant('{tmp}\requirements.txt');
  DeleteFile(Held);
  Report := 'unknown';
  if Exec(ExpandConstant('{tmp}\editor.exe'),
    'requirements --report "' + Held + '" --into "' + WizardDirValue + '"', '',
    SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0) then
    if LoadStringFromFile(Held, Told) then
      Report := String(Told);
  Log('Requirements of this computer: ' + Report);
  Asked := WizardDirValue;
end;

function Lacks(const Name: String): Boolean;
begin
  Look;
  Result := Pos('missing ' + Name + #10, Report) > 0;
end;

{ What one download or one step covers. }
function Needs(const Name: String): Boolean;
begin
  if Name = 'msvc' then
    Result := Lacks('msvc') or Lacks('sdk')
  else if Name = 'toolchain' then
    Result := Lacks('rustup') or Lacks('rust') or Lacks('cargo') or Lacks('dependencies')
  else
    Result := Lacks(Name);
end;

{ Nothing is installed without consent: the box here, or the switch when silent. }
function Consented: Boolean;
begin
  if WizardSilent then
    Result := ExpandConstant('{param:ACCEPTLICENSES|no}') = 'yes'
  else
    Result := Accept.Checked;
end;

function Wants(const Name: String): Boolean;
begin
  Result := Consented and Needs(Name);
end;

procedure Add(var Lines: String; const What, Terms: String);
begin
  Lines := Lines + '- ' + What + #13#10;
  if Terms <> '' then
    Lines := Lines + '  License terms: ' + Terms + #13#10;
  Lines := Lines + #13#10;
end;

procedure Describe;
var
  Lines: String;
begin
  Look;
  Lines := '';
  if Needs('rustup') then
    Add(Lines, 'rustup {#Rustup} (12 MB), from static.rust-lang.org',
      'https://www.rust-lang.org/policies/licenses');
  if Needs('toolchain') then
    Add(Lines, 'Rust 1.100.1 and the libraries a game is built from (about 1 GB), ' +
      'through rustup. Your default toolchain stays as it is.',
      'https://www.rust-lang.org/policies/licenses');
  if Needs('msvc') then
    Add(Lines, 'Visual Studio Build Tools with C++ and the Windows SDK (several GB), ' +
      'from Microsoft. It asks for administrator rights.',
      'https://visualstudio.microsoft.com/license-terms/');
  if Needs('godot') then
    Add(Lines, 'Godot 4.8 (67 MB), from github.com/godotengine, inside the Frameworks folder',
      'https://godotengine.org/license/');
  Accept.Visible := Lines <> '';
  if Report = 'unknown' then
    Lines := 'This computer could not be checked. Frameworks will be installed; ' +
      'its Preferences check and set up what a build needs.'
  else if Lines = '' then
    Lines := 'Everything Frameworks needs to build games is already installed.'
  else
    Lines := 'Missing on this computer:' + #13#10#13#10 + Lines;
  if Lacks('disk') then
    Lines := Lines + #13#10#13#10 + 'This disk is short of free space: building needs more.';
  Log('Requirements page: ' + Lines);
  Memo.Text := Lines;
end;

procedure InitializeWizard;
begin
  Page := CreateCustomPage(wpSelectDir, 'Requirements',
    'What building a game needs on this computer');
  Memo := TNewMemo.Create(Page);
  Memo.Parent := Page.Surface;
  Memo.SetBounds(0, 0, Page.SurfaceWidth, Page.SurfaceHeight - ScaleY(32));
  Memo.ReadOnly := True;
  Memo.ScrollBars := ssVertical;
  Accept := TNewCheckBox.Create(Page);
  Accept.Parent := Page.Surface;
  Accept.SetBounds(0, Page.SurfaceHeight - ScaleY(24), Page.SurfaceWidth, ScaleY(24));
  Accept.Caption := 'I accept these license terms. Download and install what is missing';
  Accept.Checked := False;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = Page.ID then
    Describe;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = Page.ID) and Accept.Visible and not Accept.Checked then
    Result := SuppressibleMsgBox('Without them Frameworks opens and edits, but cannot ' +
      'build a game. Continue without installing them?', mbConfirmation, MB_YESNO,
      IDYES) = IDYES;
end;

{ One line of installed.txt for each thing this installer put here. }
procedure Note(const Line: String);
var
  Held: String;
  Lines: TArrayOfString;
  I: Integer;
begin
  Held := ExpandConstant('{app}\installed.txt');
  if LoadStringsFromFile(Held, Lines) then
    for I := 0 to GetArrayLength(Lines) - 1 do
      if Lines[I] = Line then
        exit;
  SaveStringToFile(Held, Line + #13#10, True);
end;

function Ran(const What, Path, Params: String): Boolean;
var
  Code: Integer;
begin
  WizardForm.StatusLabel.Caption := What + '...';
  Result := ShellExec('', Path, Params, '', SW_SHOW, ewWaitUntilTerminated, Code) and
    ((Code = 0) or (Code = 3010));
  if Code = 3010 then
    Reboot := True;
  if not Result then
    SuppressibleMsgBox(What + ' did not finish (code ' + IntToStr(Code) + '). ' +
      'Frameworks is installed; run this installer again or use its Preferences.',
      mbError, MB_OK, IDOK);
end;

{ The installation of the Build Tools this computer has, if any. }
function BuildTools: String;
var
  Where: String;
  Code: Integer;
  Told: TExecOutput;
begin
  Result := '';
  Where := ExpandConstant('{commonpf32}\Microsoft Visual Studio\Installer\vswhere.exe');
  if not FileExists(Where) then
    exit;
  if ExecAndCaptureOutput(Where,
    '-latest -products Microsoft.VisualStudio.Product.BuildTools -property installationPath',
    '', SW_HIDE, ewWaitUntilTerminated, Code, Told) then
    if GetArrayLength(Told.StdOut) > 0 then
      Result := Trim(Told.StdOut[0]);
end;

procedure InstallBuildTools;
var
  Held, Params: String;
  Done: Boolean;
begin
  Held := BuildTools;
  Params := '--passive --wait --norestart --add {#Workload} --includeRecommended';
  if Held <> '' then
    Params := 'modify --installPath "' + Held + '" ' + Params;
  Done := Ran('Installing the C++ build tools', ExpandConstant('{tmp}\vs_buildtools.exe'), Params);
  if Held <> '' then
  begin
    if Done then
      Note('workload ' + Held);
  end
  { Also when it did not finish: what it left is this installer's to remove. }
  else if BuildTools <> '' then
    Note('buildtools ' + BuildTools);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then
    exit;
  { Before rustup, which looks for a linker as it installs. }
  if Wants('msvc') then
    InstallBuildTools;
  if Wants('rustup') then
  begin
    Note('rustup');
    Ran('Installing rustup', ExpandConstant('{tmp}\rustup-init.exe'),
      '-y --default-toolchain none --profile minimal --no-modify-path');
  end;
  { The toolchain, what games are built from, and a first graph built and loaded. }
  if Wants('toolchain') or Wants('msvc') or Wants('godot') then
  begin
    if Lacks('rustup') or Lacks('rust') then
      Note('toolchain');
    Ran('Preparing Rust and building a first graph', ExpandConstant('{app}\editor.exe'),
      'requirements prepare');
  end;
end;

function NeedRestart: Boolean;
begin
  Result := Reboot;
end;

function CargoHome: String;
begin
  Result := GetEnv('CARGO_HOME');
  if Result = '' then
    Result := GetEnv('USERPROFILE') + '\.cargo';
end;

{ A line of installed.txt, as the user reads it. }
function Shown(const Line: String): String;
begin
  if Line = 'toolchain' then
    Result := 'The Rust toolchain {#Toolchain}'
  else if Line = 'rustup' then
    Result := 'rustup, with everything in your .cargo and .rustup folders'
  else if Pos('buildtools ', Line) = 1 then
    Result := 'Visual Studio Build Tools in ' + Copy(Line, 12, Length(Line))
  else if Pos('workload ', Line) = 1 then
    Result := 'The C++ workload added to ' + Copy(Line, 10, Length(Line))
  else
    Result := Line;
end;

procedure Remove(const Line: String);
var
  Rustup, Installer: String;
  Code: Integer;
begin
  Rustup := CargoHome + '\bin\rustup.exe';
  Installer := ExpandConstant('{commonpf32}\Microsoft Visual Studio\Installer\setup.exe');
  if Line = 'toolchain' then
    Exec(Rustup, 'toolchain uninstall {#Toolchain}', '', SW_SHOW, ewWaitUntilTerminated, Code)
  else if Line = 'rustup' then
    Exec(Rustup, 'self uninstall -y', '', SW_SHOW, ewWaitUntilTerminated, Code)
  else if Pos('buildtools ', Line) = 1 then
    ShellExec('runas', Installer, 'uninstall --installPath "' + Copy(Line, 12, Length(Line)) +
      '" --passive --norestart', '', SW_SHOW, ewWaitUntilTerminated, Code)
  else if Pos('workload ', Line) = 1 then
    ShellExec('runas', Installer, 'modify --installPath "' + Copy(Line, 10, Length(Line)) +
      '" --remove {#Workload} --passive --norestart', '', SW_SHOW, ewWaitUntilTerminated, Code);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Lines: TArrayOfString;
  Listed: String;
  I: Integer;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  if LoadStringsFromFile(ExpandConstant('{app}\installed.txt'), Lines) then
  begin
    Listed := '';
    for I := 0 to GetArrayLength(Lines) - 1 do
      Listed := Listed + '- ' + Shown(Lines[I]) + #13#10;
    if SuppressibleMsgBox('This installer also installed:' + #13#10#13#10 + Listed + #13#10 +
      'Remove them too? Anything else that has used them since will stop working.',
      mbConfirmation, MB_YESNO, IDYES) = IDYES then
      for I := GetArrayLength(Lines) - 1 downto 0 do
        Remove(Lines[I]);
  end;
  DeleteFile(ExpandConstant('{app}\installed.txt'));
  if SuppressibleMsgBox('Also delete the preferences, recovery drafts and build results of ' +
    'Frameworks? Your projects are not touched.', mbConfirmation,
    MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
    DelTree(ExpandConstant('{localappdata}\Frameworks'), True, True, True);
end;
