#define Exe "fiscaldoc.exe"
#define ProgId "FiscalDoc.Document"
#define Version GetVersionNumbersString("..\target\release\" + Exe)

[Setup]
AppId={{F08AF625-CC6F-4BCD-B5A9-0BFBC1505A9A}
AppName=FiscalDoc
AppVerName=FiscalDoc
AppVersion={#Version}
AppPublisher=xp3z41x
AppMutex=FiscalDocRunning
VersionInfoVersion={#Version}
SetupArchitecture=x64
MinVersion=10.0.14393
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\FiscalDoc
DisableDirPage=yes
DisableProgramGroupPage=yes
ChangesAssociations=yes
SetupIconFile=..\assets\fiscaldoc.ico
UninstallDisplayIcon={app}\{#Exe}
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=FiscalDoc-Setup

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "xml"; Description: "Abrir arquivos .xml com o FiscalDoc"; GroupDescription: "Associação de arquivos:"

[Files]
Source: "..\target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\FiscalDoc"; Filename: "{app}\{#Exe}"

[Registry]
Root: HKA; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "Documento fiscal eletrônico"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Exe},0"
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.xml\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "FiscalDoc"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}\SupportedTypes"; ValueType: string; ValueName: ".xml"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKA; Subkey: "Software\FiscalDoc"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\FiscalDoc\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "FiscalDoc"
Root: HKA; Subkey: "Software\FiscalDoc\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Visualizador e impressor de documentos fiscais eletrônicos"
Root: HKA; Subkey: "Software\FiscalDoc\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xml"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "FiscalDoc"; ValueData: "Software\FiscalDoc\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "ms-settings:defaultapps?{code:RegistrationScope}=FiscalDoc"; Description: "Confirmar o FiscalDoc como padrão para .xml nas Configurações do Windows"; Flags: shellexec nowait postinstall skipifsilent; Tasks: xml; Check: AnotherAppIsDefault
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,FiscalDoc}"; Flags: nowait postinstall skipifsilent

[Code]
const
  XmlKey = 'Software\Classes\.xml';
  OwnKey = 'Software\FiscalDoc';
  PreviousValue = 'PreviousXmlHandler';
  ChoiceKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.xml\UserChoice';

function RegistrationScope(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := 'registeredAppMachine'
  else
    Result := 'registeredAppUser';
end;

function AnotherAppIsDefault: Boolean;
var
  Chosen: String;
begin
  Result := RegQueryStringValue(HKCU, ChoiceKey, 'ProgId', Chosen) and (Chosen <> '{#ProgId}');
end;

procedure TakeXml;
var
  Current: String;
begin
  if not RegQueryStringValue(HKA, XmlKey, '', Current) then
    Current := '';
  if Current <> '{#ProgId}' then
  begin
    RegWriteStringValue(HKA, OwnKey, PreviousValue, Current);
    RegWriteStringValue(HKA, XmlKey, '', '{#ProgId}');
  end;
end;

procedure ReturnXml;
var
  Current, Previous: String;
begin
  if RegQueryStringValue(HKA, XmlKey, '', Current) and (Current = '{#ProgId}') then
  begin
    if RegQueryStringValue(HKA, OwnKey, PreviousValue, Previous) and (Previous <> '') then
      RegWriteStringValue(HKA, XmlKey, '', Previous)
    else
      RegDeleteValue(HKA, XmlKey, '');
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('xml') then
      TakeXml
    else
      ReturnXml;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    ReturnXml;
end;
