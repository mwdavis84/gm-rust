# Run in Windows PowerShell. Generates a silent MP4 for the hidden playback test.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Editing.MediaComposition,Windows.Media.Editing,ContentType=WindowsRuntime]
$null = [Windows.Media.Editing.MediaClip,Windows.Media.Editing,ContentType=WindowsRuntime]
$null = [Windows.UI.Colors,Windows.UI,ContentType=WindowsRuntime]
$null = [Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
$null = [Windows.Media.Transcoding.TranscodeFailureReason,Windows.Media.Transcoding,ContentType=WindowsRuntime]

$composition = New-Object Windows.Media.Editing.MediaComposition
$add = [System.Collections.Generic.ICollection[Windows.Media.Editing.MediaClip]].GetMethod('Add')
foreach ($color in @([Windows.UI.Colors]::Blue, [Windows.UI.Colors]::Green, [Windows.UI.Colors]::Red)) {
    $clip = [Windows.Media.Editing.MediaClip]::CreateFromColor($color, [TimeSpan]::FromSeconds(2))
    $add.Invoke($composition.Clips, @($clip))
}

$target = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\target'))
$null = [IO.Directory]::CreateDirectory($target)
$path = Join-Path $target 'color-sample.mp4'
if (!(Test-Path -LiteralPath $path)) {
    $null = New-Item -ItemType File -Path $path
}
$methods = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1
}
$getFile = ($methods | Where-Object {
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
}).MakeGenericMethod([Windows.Storage.StorageFile])
$file = $getFile.Invoke($null, @([Windows.Storage.StorageFile]::GetFileFromPathAsync($path))).GetAwaiter().GetResult()
$render = ($methods | Where-Object {
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperationWithProgress`2'
}).MakeGenericMethod([Windows.Media.Transcoding.TranscodeFailureReason], [double])
$result = $render.Invoke($null, @($composition.RenderToFileAsync($file))).GetAwaiter().GetResult()
if ($result -ne [Windows.Media.Transcoding.TranscodeFailureReason]::None) {
    throw "Video fixture generation failed ($result)."
}
Get-Item -LiteralPath $path | Select-Object FullName, Length
