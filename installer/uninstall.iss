// Removal of what installed.txt names; whatever is in doubt is left. Part of
// [Code] in frameworks.iss.

{ The folder, when it may be deleted whole: not a drive, not the user's folder or
  one above it, and still holding what makes it that home of rustup. }
function Deletable(const Folder, Holds: String): String;
var
  Full, Profile: String;
begin
  Result := '';
  Profile := GetEnv('USERPROFILE');
  if not Absolute(Folder) or not Absolute(Profile) then
    exit;
  Full := RemoveBackslashUnlessRoot(ExpandFileName(Folder));
  Profile := RemoveBackslashUnlessRoot(ExpandFileName(Profile));
  if (Length(Full) <= 3) or
    (Pos(Lowercase(AddBackslash(Full)), Lowercase(AddBackslash(Profile))) = 1) then
    exit;
  if FileExists(AddBackslash(Full) + Holds) then
    Result := Full;
end;

{ The folder a line lets be deleted, else nothing. }
function Home(const Line: String): String;
begin
  Result := Deletable(PathOf('cargohome', Line), 'bin\rustup.exe');
  if Result = '' then
    Result := Deletable(PathOf('rustuphome', Line), 'settings.toml');
end;

{ One of rustup's programs, in a bin folder. }
function Proxy(const Path: String): Boolean;
var
  Names: TArrayOfString;
  I: Integer;
begin
  Result := False;
  if CompareText(ExtractFileName(ExtractFileDir(Path)), 'bin') <> 0 then
    exit;
  Names := StringSplit('{#Proxies}', [' '], stExcludeEmpty);
  for I := 0 to GetArrayLength(Names) - 1 do
    if CompareText(ExtractFileName(Path), Names[I] + '.exe') = 0 then
      Result := True;
end;

{ An earlier installer wrote these before it installed anything: left. }
function Legacy(const Line: String): Boolean;
begin
  Result := (Line = 'rustup') or (Line = 'toolchain');
end;

{ A claim whose marker is gone: what is there now is not this installer's. }
function Unclaimed(const Line: String): Boolean;
begin
  Result := False;
  if Marker(Line) <> '' then
    Result := not Has(Marker(Line), Line);
end;

{ A line as the user reads it, and nothing for one that is ignored. }
function Shown(const Line: String): String;
begin
  Result := '';
  if Unclaimed(Line) then
    exit;
  if Line = 'rustup' then
    Result := 'rustup from an earlier version stays (to remove it: rustup self uninstall)'
  else if Line = 'toolchain' then
    Result := 'A Rust toolchain from an earlier version stays (to remove it: ' +
      'rustup toolchain uninstall {#Toolchain})'
  else if PathOf('toolchain', Line) <> '' then
    Result := 'The Rust toolchain {#Toolchain}'
  else if PathOf('appentry', Line) <> '' then
    Result := 'rustup in the list of installed apps'
  else if Home(Line) <> '' then
    Result := 'The folder ' + Home(Line) + ', with everything in it'
  else if Proxy(PathOf('proxy', Line)) then
    Result := 'The programs of rustup added to ' + ExtractFileDir(PathOf('proxy', Line))
  else if PathOf('buildtools', Line) <> '' then
    Result := 'Visual Studio Build Tools in ' + PathOf('buildtools', Line)
  else if PathOf('workload', Line) <> '' then
    Result := 'The C++ workload added to ' + PathOf('workload', Line);
end;

{ The Visual Studio installer, run elevated. 3010: done, a restart is pending. }
function Studio(const Arguments: String): Boolean;
var
  Code: Integer;
begin
  Result := ShellExec('runas',
    ExpandConstant('{commonpf32}\Microsoft Visual Studio\Installer\setup.exe'),
    Arguments + ' --passive --norestart', '', SW_SHOW, ewWaitUntilTerminated, Code);
  if Result then
    Result := (Code = 0) or (Code = 3010);
end;

{ False when what the line names could not be removed. }
function Remove(const Line: String): Boolean;
var
  Path: String;
  Code: Integer;
begin
  Result := True;
  { Asked again: the user may have changed things while reading the question. }
  if Unclaimed(Line) then
    exit;
  if PathOf('toolchain', Line) <> '' then
  begin
    { From the home it was put in, whatever the variable says today. }
    Path := PathOf('toolchain', Line);
    SetVariable('RUSTUP_HOME', Path);
    if not Exec(CargoHome + '\bin\rustup.exe', 'toolchain uninstall {#Toolchain}', '',
      SW_SHOW, ewWaitUntilTerminated, Code) then
      Log('rustup did not start: ' + SysErrorMessage(Code));
    Result := not DirExists(Path + '\toolchains\{#Toolchain}');
  end
  else if PathOf('appentry', Line) <> '' then
  begin
    if RegKeyExists(HKEY_CURRENT_USER, '{#RustupEntry}') then
      Result := RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, '{#RustupEntry}');
  end
  else if Home(Line) <> '' then
  begin
    Path := Home(Line);
    Result := DelTree(Path, True, True, True);
  end
  else if Proxy(PathOf('proxy', Line)) then
  begin
    Path := PathOf('proxy', Line);
    if FileExists(Path) then
      Result := DeleteFile(Path);
  end
  else if PathOf('buildtools', Line) <> '' then
    Result := Studio('uninstall --installPath "' + PathOf('buildtools', Line) + '"')
  else if PathOf('workload', Line) <> '' then
    Result := Studio('modify --installPath "' + PathOf('workload', Line) +
      '" --remove {#Workload}');
end;

{ The files and folders of rustup go last: removing a toolchain needs them. }
function Last(const Line: String): Boolean;
begin
  Result := (Pos('cargohome ', Line) = 1) or (Pos('rustuphome ', Line) = 1) or
    (Pos('proxy ', Line) = 1);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Lines: TArrayOfString;
  Listed, Item, Kept: String;
  I, Pass: Integer;
  Removes: Boolean;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  if LoadStringsFromFile(ExpandConstant('{app}\installed.txt'), Lines) then
  begin
    Listed := '';
    Removes := False;
    for I := 0 to GetArrayLength(Lines) - 1 do
    begin
      Item := Shown(Lines[I]);
      if (Item <> '') and not Legacy(Lines[I]) then
        Removes := True;
      if (Item <> '') and (Pos('- ' + Item + #13#10, Listed) = 0) then
        Listed := Listed + '- ' + Item + #13#10;
    end;
    { No is the answer unless the user says otherwise, also when silent. }
    if (Listed <> '') and not Removes then
      SuppressibleMsgBox('Left on this computer:' + #13#10#13#10 + Listed,
        mbInformation, MB_OK, IDOK);
    if Removes then
      if SuppressibleMsgBox('This installer also installed:' + #13#10#13#10 + Listed + #13#10 +
        'Remove them too? Everything in the folders listed is removed, also what was ' +
        'added since, such as tools and credentials. Anything else that has used them ' +
        'will stop working.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      begin
        Kept := '';
        for Pass := 0 to 1 do
          for I := GetArrayLength(Lines) - 1 downto 0 do
            if Last(Lines[I]) = (Pass = 1) then
            begin
              { Named before the attempt: a half removed folder no longer says
                what it was. }
              Item := Shown(Lines[I]);
              if not Remove(Lines[I]) then
                Kept := Kept + '- ' + Item + #13#10;
            end;
        if Kept <> '' then
          SuppressibleMsgBox('Could not be removed, so remove it yourself:' + #13#10#13#10 +
            Kept, mbError, MB_OK, IDOK);
      end;
    { With the list gone the markers mean nothing: none is left behind. }
    for I := 0 to GetArrayLength(Lines) - 1 do
      if Marker(Lines[I]) <> '' then
        DeleteFile(Marker(Lines[I]));
  end;
  DeleteFile(ExpandConstant('{app}\installed.txt'));
  DeleteFile(ExpandConstant('{app}\installed.txt.new'));
  if SuppressibleMsgBox('Also delete the preferences, recovery drafts and build results of ' +
    'Frameworks? Your projects are not touched.', mbConfirmation,
    MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
    DelTree(ExpandConstant('{localappdata}\Frameworks'), True, True, True);
end;
