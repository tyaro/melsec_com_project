#!/usr/bin/env pwsh
<#
Run a real PLC test for the melsec_mc example.

Usage:
  .\scripts\run_real_test.ps1 -Ip 192.168.1.40 -Port 4020

This script will:
  - check basic connectivity (ping + TCP port test)
  - run the `examples/simple.rs` example with RUST_LOG=debug
  - save output to `logs\real_run_<timestamp>.txt`

Notes:
  - Run from the repository root (where Cargo.toml is).
  - This script does not modify the code; it only runs the example.
  - You will be prompted before continuing if the TCP port test fails.
#>

param(
    [string]$Ip = '192.168.1.40',
    [int]$Port = 4020
)

Set-Location -Path $PSScriptRoot\..\ | Out-Null

if (-not (Test-Path .\logs)) { New-Item -ItemType Directory -Path .\logs | Out-Null }

Write-Host "=== Connectivity checks for ${Ip}:${Port} ==="
Write-Host "* Ping"
Test-Connection -ComputerName $Ip -Count 2

Write-Host "* TCP port test"
$tn = Test-NetConnection -ComputerName $Ip -Port $Port -InformationLevel Detailed
Write-Host $tn

if (-not $tn.TcpTestSucceeded) {
    Write-Warning "TCP port test failed (TcpTestSucceeded: $($tn.TcpTestSucceeded))."
    $ans = Read-Host "Continue anyway? (y/N)"
    if ($ans -ne 'y' -and $ans -ne 'Y') {
        Write-Host "Aborting as requested."; exit 1
    }
}

$ts = (Get-Date).ToString('yyyyMMdd_HHmm')
$env:RUST_LOG = 'debug'

Write-Host "Running example 'simple' and writing logs to .\logs\real_run_$ts.txt"
cargo run --example simple *>&1 | Tee-Object -FilePath .\logs\real_run_$ts.txt

Write-Host "Done. Log saved to .\logs\real_run_$ts.txt"
