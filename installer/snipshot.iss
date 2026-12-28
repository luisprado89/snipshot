[Setup]
AppId={{8F9E2A1B-4C3D-4E5F-9A8B-1C2D3E4F5A6B}
AppName=Snipshot
AppVersion=0.1.0
AppPublisher=Luis Darwin Prado Cisneros
AppPublisherURL=https://github.com/luisprado89/snipshot
DefaultDirName={autopf}\Snipshot
DefaultGroupName=Snipshot
UninstallDisplayIcon={app}\snipshot.exe
OutputDir=..\target\installer
OutputBaseFilename=Snipshot-Setup-v0.1.0
Compression=lzma
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
spanish.StartupTask=Iniciar Snipshot automáticamente al iniciar Windows
english.StartupTask=Start Snipshot automatically when Windows starts
spanish.FinishedNote=IMPORTANTE: Snipshot se ejecuta minimizado en la bandeja del sistema (junto al reloj) y no abrirá ninguna ventana.%n%nPulsa Ctrl + Shift + S para hacer tu primera captura.
english.FinishedNote=IMPORTANT: Snipshot runs minimized in the system tray (next to the clock) and will not open a main window.%n%nPress Ctrl + Shift + S to take your first screenshot.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "startupicon"; Description: "{cm:StartupTask}"; GroupDescription: "{cm:AdditionalIcons}"

[Registry]
; Escribe la clave de inicio automático solo si el usuario marca la casilla
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Snipshot"; ValueData: """{app}\snipshot.exe"""; Flags: uninsdeletevalue; Tasks: startupicon

[Files]
Source: "..\target\release\snipshot.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Snipshot"; Filename: "{app}\snipshot.exe"
Name: "{autodesktop}\Snipshot"; Filename: "{app}\snipshot.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\snipshot.exe"; Description: "{cm:LaunchProgram,Snipshot}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurPageChanged(CurPageID: Integer);
var
  AvailableHeight: Integer;
begin
  if CurPageID = wpFinished then
  begin
    WizardForm.FinishedLabel.WordWrap := True;
    WizardForm.FinishedLabel.AutoSize := False;
    WizardForm.FinishedLabel.Caption :=
      WizardForm.FinishedLabel.Caption + #13#10 + #13#10 +
      CustomMessage('FinishedNote');
    AvailableHeight := WizardForm.FinishedPage.ClientHeight - WizardForm.FinishedLabel.Top - ScaleY(12);
    WizardForm.FinishedLabel.Height := AvailableHeight;
    WizardForm.FinishedLabel.Width := WizardForm.FinishedPage.ClientWidth - WizardForm.FinishedLabel.Left - ScaleX(16);
    WizardForm.FinishedLabel.AdjustHeight;
  end;
end;