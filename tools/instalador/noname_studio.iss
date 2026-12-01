; Instalador de NoName Studio para Windows: la app + el motor de separación con IA (Python portátil y
; modelos). Se instala en la carpeta del usuario (sin permisos de administrador) para que la app se
; pueda actualizar sola desde GitHub cambiando su propio .exe.
#define Version GetEnv("NN_VERSION")
#define Raiz "..\.."

[Setup]
AppId={{6C1F4E3A-9B2D-4E7A-A5C1-NONAMESTUDIO1}
AppName=NoName Studio
AppVersion={#Version}
AppPublisher=NoName-IA
DefaultDirName={localappdata}\Programs\NoName Studio
DefaultGroupName=NoName Studio
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#Raiz}\instalador\salida
OutputBaseFilename=NoNameStudio-Setup-{#Version}
Compression=lzma2/fast
SolidCompression=no
DiskSpanning=no
WizardStyle=modern
UninstallDisplayIcon={app}\NoNameStudio.exe
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "escritorio"; Description: "Crear un acceso directo en el escritorio"; GroupDescription: "Accesos directos:"

[Files]
Source: "{#Raiz}\target\release\NoNameStudio.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Raiz}\motor\*"; DestDir: "{app}\motor"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\NoName Studio"; Filename: "{app}\NoNameStudio.exe"
Name: "{autodesktop}\NoName Studio"; Filename: "{app}\NoNameStudio.exe"; Tasks: escritorio

[Run]
Filename: "{app}\NoNameStudio.exe"; Description: "Abrir NoName Studio"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\NoNameStudio.viejo.exe"
Type: files; Name: "{app}\NoNameStudio.nuevo.exe"
