<#
parse_stress_logs.ps1
PowerShell helper to summarize and extract sample matches from stress test logs.

Usage examples:
# Scan logs directory (default .\logs)
PS> .\scripts\parse_stress_logs.ps1

# Scan an archive zip and write results to .\logs\parse_results
PS> .\scripts\parse_stress_logs.ps1 -ArchiveZip .\logs\archive\parallel_real_rw_stress_20251106_101522.zip -OutDir .\logs\parse_results -SampleCount 5

# Parameters
# -LogDir     : directory containing individual log files (default .\logs)
# -ArchiveZip : optional zip file containing logs (if provided the zip is expanded to temp and scanned)
# -OutDir     : output directory for summary and sample extracts
# -SampleCount: how many sample lines to keep per pattern
#>
param(
    [string]$LogDir = ".\logs",
    [string]$ArchiveZip = $null,
    [string]$OutDir = ".\logs\parse_results",
    [int]$SampleCount = 3
)

Set-StrictMode -Version Latest

function Write-Log { param($s); Write-Host $s }

# Patterns we look for by default
$patterns = @{
    'C0_60' = 'C0 60|60 C0'        # device end code bytes
    'ERROR_10061' = '10061'        # Winsock connection refused
    'ERROR_10054' = '10054'        # Winsock connection reset
    'MC_RETRY' = 'MC RETRY'        # library retry log marker
}

# prepare output dir
if (-not (Test-Path $OutDir)) { New-Item -ItemType Directory -Path $OutDir | Out-Null }

$tempExtract = $null
$scanPath = $LogDir

if ($ArchiveZip) {
    if (-not (Test-Path $ArchiveZip)) { throw "Archive zip not found: $ArchiveZip" }
    $ts = Get-Date -Format "yyyyMMdd_HHmmss"
    $tempExtract = Join-Path $env:TEMP ("melsec_parse_$ts")
    if (Test-Path $tempExtract) { Remove-Item -Recurse -Force $tempExtract }
    New-Item -ItemType Directory -Path $tempExtract | Out-Null
    Write-Log "Expanding archive $ArchiveZip -> $tempExtract"
    Expand-Archive -Path $ArchiveZip -DestinationPath $tempExtract -Force
    $scanPath = $tempExtract
}

# find log files
$logFiles = Get-ChildItem -Path $scanPath -Filter "*.log" -File -Recurse -ErrorAction SilentlyContinue | Sort-Object Name
if (-not $logFiles -or $logFiles.Count -eq 0) {
    Write-Log "No .log files found under $scanPath"
    if ($tempExtract) { Remove-Item -Recurse -Force $tempExtract -ErrorAction SilentlyContinue }
    exit 0
}

Write-Log "Found $($logFiles.Count) log files to scan."

# summary results
$summary = [System.Collections.Generic.List[psobject]]::new()

foreach ($key in $patterns.Keys) {
    $pat = $patterns[$key]
    Write-Log "Scanning for pattern '$key' => /$pat/"
    $foundMatches = Select-String -Pattern $pat -Path $logFiles.FullName -AllMatches -ErrorAction SilentlyContinue
    $count = 0
    if ($foundMatches) { $count = ($foundMatches | Measure-Object).Count }

    # collect sample lines (unique) up to SampleCount
    $samples = @()
    if ($count -gt 0) {
        $grouped = $foundMatches | Select-Object -Property Path, LineNumber, Line
        # pick first distinct Line entries
        $distinct = $grouped | Select-Object -Unique -Property Line
        $samples = $distinct | Select-Object -First $SampleCount
        # write sample file
        $sampleFile = Join-Path $OutDir ("sample_$key.txt")
        $samples | ForEach-Object { "{0}:{1} {2}" -f $_.Path, $_.LineNumber, $_.Line } | Out-File -FilePath $sampleFile -Encoding UTF8
    }

    $summary.Add([pscustomobject]@{
        Pattern = $key
        Regex = $pat
        Count = $count
        SampleFile = if ($count -gt 0) { Join-Path $OutDir ("sample_$key.txt") } else { "" }
    })
}

# write summary csv and pretty print
$summaryFile = Join-Path $OutDir "summary.csv"
$summary | Export-Csv -Path $summaryFile -NoTypeInformation -Encoding UTF8

Write-Log "Summary:"
$summary | Format-Table -AutoSize
Write-Log "Wrote summary to: $summaryFile"

if ($summary | Where-Object { $_.Count -gt 0 }) {
    Write-Log "Sample files written into: $OutDir"
}

# cleanup
if ($tempExtract) {
    Write-Log "Removing temporary extraction folder: $tempExtract"
    Remove-Item -Recurse -Force $tempExtract -ErrorAction SilentlyContinue
}

Write-Log "Done."
