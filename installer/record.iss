// installed.txt, which the uninstaller reads. Part of [Code] in frameworks.iss.

function MoveOver(const Source, Target: String; Flags: Cardinal): Boolean;
  external 'MoveFileExW@kernel32.dll stdcall';

{ A drive letter and a root: any other path depends on where it is read from. }
function Absolute(const Path: String): Boolean;
begin
  Result := False;
  if Length(Path) >= 3 then
    Result := (Path[2] = ':') and ((Path[3] = '\') or (Path[3] = '/'));
end;

{ rustup-init may resolve a relative home elsewhere: nothing in one is claimed. }
function Claimable(const Name: String): Boolean;
begin
  Result := (GetEnv(Name) = '') or Absolute(GetEnv(Name));
end;

{ Whether the list in this file has the line. }
function Has(const List, Line: String): Boolean;
var
  Lines: TArrayOfString;
  I: Integer;
begin
  Result := False;
  if LoadStringsFromFile(List, Lines) then
    for I := 0 to GetArrayLength(Lines) - 1 do
      if Lines[I] = Line then
        Result := True;
end;

{ A line added to a list; UTF-8, as some hold a path. The list is written aside
  and moved over, so that no path is left cut short. }
procedure Enter(const List, Line: String);
var
  Lines: TArrayOfString;
  I: Integer;
begin
  if Has(List, Line) then
    exit;
  { A list that cannot be read is left as it is: writing one line over it would
    lose what it records. }
  if FileExists(List) and not LoadStringsFromFile(List, Lines) then
  begin
    Log('Not recorded, so it stays at uninstall: ' + Line);
    exit;
  end;
  I := GetArrayLength(Lines);
  SetArrayLength(Lines, I + 1);
  Lines[I] := Line;
  { 9: replace the old list, and return once the move is on the disk. }
  if not SaveStringsToUTF8File(List + '.new', Lines, False) or
    not MoveOver(List + '.new', List, 9) then
    Log('Not recorded, so it stays at uninstall: ' + Line);
end;

{ One line of installed.txt for each thing put here. }
procedure Note(const Line: String);
begin
  Enter(ExpandConstant('{app}\installed.txt'), Line);
end;

{ The path of a line of this kind; nothing when the line is not a whole one. }
function PathOf(const Kind, Line: String): String;
begin
  Result := '';
  if Pos(Kind + ' ', Line) = 1 then
    Result := Copy(Line, Length(Kind) + 2, Length(Line));
  if not Absolute(Result) then
    Result := '';
end;

{ The file inside what a line claims that lists the line too. It goes when the
  folder does, as at `rustup self uninstall`: what is installed there again is the
  user's. Nothing for the lines of the Build Tools and of earlier versions. }
function Marker(const Line: String): String;
var
  Folder: String;
begin
  Result := '';
  if PathOf('toolchain', Line) <> '' then
    Folder := PathOf('toolchain', Line) + '\toolchains\{#Toolchain}'
  else if PathOf('rustuphome', Line) <> '' then
    Folder := PathOf('rustuphome', Line)
  else if PathOf('cargohome', Line) <> '' then
    Folder := PathOf('cargohome', Line) + '\bin'
  { The entry in the installed apps stands with the programs it names. }
  else if PathOf('appentry', Line) <> '' then
    Folder := PathOf('appentry', Line) + '\bin'
  else if PathOf('proxy', Line) <> '' then
    Folder := ExtractFileDir(PathOf('proxy', Line))
  else
    exit;
  Result := AddBackslash(Folder) + 'frameworks.claim';
end;

{ Listed first: a claim cut short has no marker, and so counts for nothing. }
procedure Claim(const Line: String);
begin
  Note(Line);
  Enter(Marker(Line), Line);
end;
