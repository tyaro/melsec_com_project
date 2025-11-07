Add-Type -AssemblyName System.IO.Compression.FileSystem
$original = 'RELEASE_BODY_v0.4.0.multi.with-sha.md'
$outFile = 'RELEASE_BODY_v0.4.0.multi.with-sha.content4.md'
# copy original
Get-Content $original | Set-Content $outFile
Add-Content $outFile "`n---`n"
Add-Content $outFile "## Release artifact contents (summary)"
$zips = @(
  'release_artifacts\\melsec_mc-windows-x86_64-v0.4.0.zip',
  'release_artifacts\\ci-builds\\melsec_com-main-linux-x86_64.zip',
  'release_artifacts\\ci-builds\\build-artifacts-linux-aarch64\\melsec_com-main-linux-aarch64.zip',
  'release_artifacts\\ci-builds\\build-artifacts-macos-aarch64\\melsec_com-main-macos-aarch64.zip'
)
foreach($zip in $zips){
  if(-not (Test-Path $zip)){
    Add-Content $outFile "`n### $zip`n`n_Artifact not found in repository path._`n"
    continue
  }
  $base = [System.IO.Path]::GetFileName($zip)
  Add-Content $outFile "`n### $base`n"
  try{
    $zf = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path $zip).Path)
    $entries = $zf.Entries | ForEach-Object { $_.FullName } | Sort-Object
    $zf.Dispose()
    if($entries.Count -eq 0){
      Add-Content $outFile "_empty archive_`n"
      continue
    }
    # normalize display names
    $display = @()
    foreach($e in $entries){
      $name = $e -replace '\\','/'
      $bn = [System.IO.Path]::GetFileName($name)
      $bn_display = $bn -replace '-[0-9a-f]{6,}$',''
      if($bn -match '\.exe$') { $type = 'Windows exe' }
      elseif($bn -match '\.d$') { $type = 'debug/obj' }
      elseif($bn -notmatch '\.') { $type = 'Unix executable' }
      else { $type = 'file' }
      $display += "- $bn_display ($type) — `$name`
"
    }
    $display = $display | Select-Object -Unique
    Add-Content $outFile "The archive contains the following files (normalized names; original file names in backticks):`n"
    Add-Content $outFile "```"
    foreach($line in $display){ Add-Content $outFile $line }
    Add-Content $outFile "```"
  } catch{
    Add-Content $outFile "_failed to read archive: $($_.Exception.Message)_`n"
  }
}
# update release
gh release edit v0.4.0 --repo tyaro/melsec_com --notes-file $outFile
Write-Host "WROTE:$outFile"
