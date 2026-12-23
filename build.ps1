# Uses the C# compiler that ships with Windows; nothing to install.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$fw = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
$common = '/nologo', '/codepage:65001', '/platform:x64', '/optimize+', '/r:System.Web.Extensions.dll'
$testExe = Join-Path ([IO.Path]::GetTempPath()) 'OptiAppTest.exe'

& "$fw\csc.exe" @common "/out:$testExe" Core.cs Strings.cs Test.cs
if ($LASTEXITCODE) { exit 1 }
& $testExe
if ($LASTEXITCODE) { exit 1 }

& "$fw\csc.exe" @common /target:winexe /win32icon:OptiApp.ico /r:System.Drawing.dll /out:OptiApp.exe "/lib:$fw\WPF" /r:PresentationFramework.dll /r:PresentationCore.dll /r:WindowsBase.dll /r:System.Xaml.dll /res:Window.xaml,Window.xaml Core.cs Strings.cs App.cs
exit $LASTEXITCODE
