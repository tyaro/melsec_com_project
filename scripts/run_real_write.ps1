#!/usr/bin/env pwsh
param(
    [string]$Ip = '192.168.1.40',
    [int]$Port = 4020,
    [switch]$Reverse
)

Set-Location -Path $PSScriptRoot\.. | Out-Null
if (-not (Test-Path .\logs)) { New-Item -ItemType Directory -Path .\logs | Out-Null }

$env:PLC_ADDR = $Ip
$env:PLC_PORT = "$Port"
$env:RUST_LOG = 'debug'
if ($Reverse) { $env:REVERSE = '1' }

$ts = (Get-Date).ToString('yyyyMMdd_HHmm')
$revMsg = if ($Reverse) { ' (REVERSE mode)' } else { '' }
Write-Host "Running do_write_m20 example against ${Ip}:$Port$revMsg and writing logs to .\logs\real_write_do_write_m20_${ts}.txt"
cargo run --example do_write_m20 *>&1 | Tee-Object -FilePath .\logs\real_write_do_write_m20_${ts}.txt
Write-Host "Done. Log: .\logs\real_write_do_write_m20_${ts}.txt"