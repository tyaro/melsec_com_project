# Start mock-server as a detached process and redirect logs
param(
    [string]$listen = '127.0.0.1:5000',
    [string]$udp = '127.0.0.1:5001'
)

$log = Join-Path $PSScriptRoot 'mock-server.log'
$err = Join-Path $PSScriptRoot 'mock-server.err'

Write-Output "Starting mock-server (listen=$listen udp=$udp). Logs: $log / $err"
Start-Process -FilePath 'cargo' -ArgumentList "run -p melsec_mc_mock --bin mock-server -- --listen $listen --udp $udp" -RedirectStandardOutput $log -RedirectStandardError $err -NoNewWindow -PassThru | Out-Null
Start-Sleep -Seconds 1
Write-Output 'mock-server started (detached). Give it a moment to warm up then check logs.'
