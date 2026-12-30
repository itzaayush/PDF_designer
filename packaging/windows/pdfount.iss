; The Windows installer for PDFount (Inno Setup 6.3 or later). Built by package.ps1, which passes
; Version, Stage (the folder with the files to install), Root (the repository) and Out (where the
; installer goes).
;
; It installs for the person who runs it, without asking for an administrator: the app goes to
; %LOCALAPPDATA%\Programs\PDFount. `PDFount-Setup.exe /ALLUSERS` installs for everyone instead.

#ifndef Version
  #error package.ps1 passes /DVersion
#endif

[Setup]
; Never change AppId: it is how an update finds the copy that is already installed.
AppId={{B1D5E0C7-7A3C-4E0E-9C53-4F0A6D2C8E17}
AppName=PDFount
AppVersion={#Version}
AppVerName=PDFount {#Version}
AppPublisher=Ayush Sharma
AppPublisherURL=https://github.com/itzaayush/PDF_designer
AppSupportURL=https://github.com/itzaayush/PDF_designer/issues
AppUpdatesURL=https://github.com/itzaayush/PDF_designer/releases
VersionInfoVersion={#Version}
VersionInfoDescription=PDFount Setup
DefaultDirName={autopf}\PDFount
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
SetupIconFile={#Root}\assets\app-icon\pdfount.ico
UninstallDisplayIcon={app}\pdfount.exe
UninstallDisplayName=PDFount
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
LZMAUseSeparateProcess=yes
OutputDir={#Out}
OutputBaseFilename=PDFount-Setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[InstallDelete]
Type: filesandordirs; Name: "{app}\models"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\PDFount"; Filename: "{app}\pdfount.exe"; WorkingDir: "{app}"; Comment: "Edit PDFs in their own fonts"
Name: "{autodesktop}\PDFount"; Filename: "{app}\pdfount.exe"; WorkingDir: "{app}"; Comment: "Edit PDFs in their own fonts"; Tasks: desktopicon

[Registry]
; "Open with" and Settings > Default apps offer PDFount for PDF files. Nothing is taken over:
; Windows changes the default app only when the user does. Icon 2 of the exe is the PDF file icon.
Root: HKA; Subkey: "Software\Classes\PDFount.Document"; ValueType: string; ValueName: ""; ValueData: "PDF document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\PDFount.Document\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\pdfount.exe,-2"
Root: HKA; Subkey: "Software\Classes\PDFount.Document\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\pdfount.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "PDFount.Document"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\pdfount.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "PDFount"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\pdfount.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\pdfount.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\pdfount.exe\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKA; Subkey: "Software\PDFount\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "PDFount"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\PDFount\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Edit PDFs in their own fonts"
Root: HKA; Subkey: "Software\PDFount\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "PDFount.Document"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "PDFount"; ValueData: "Software\PDFount\Capabilities"; Flags: uninsdeletevalue
; Start, Run and a terminal find "pdfount".
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\pdfount.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\pdfount.exe"; Flags: uninsdeletekey

[Run]
Filename: "{app}\pdfount.exe"; Description: "{cm:LaunchProgram,PDFount}"; Flags: nowait postinstall skipifsilent
