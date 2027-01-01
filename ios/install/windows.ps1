# Runs one of the scripts beside this in WSL. Its .cmd file starts it.
param([string]$Script)
$env:WSL_UTF8 = '1'

function Stop-Here([string[]]$Lines) {
    Write-Host ''
    $Lines | ForEach-Object { Write-Host $_ }
    exit 1
}

# Docker's own ones have nothing to run this with.
$all = @()
if (Get-Command wsl.exe -ErrorAction SilentlyContinue) {
    $all = @(wsl.exe --list --quiet 2>$null | ForEach-Object { $_.Trim([char]0, ' ') } | Where-Object { $_ -and $_ -notlike 'docker-desktop*' })
}
if (-not $all) {
    Stop-Here 'This needs WSL, which is Linux inside Windows, from Microsoft. To get it:', '',
        '  1. Right-click the Start button and open "Terminal (Admin)".',
        '  2. Type this and press Enter:  wsl --install -d Ubuntu',
        '  3. Restart the computer, and choose a name and password when Ubuntu opens.',
        '  4. Open this file again.'
}

# The cable is Windows' own, so Apple's driver has to be here.
if ($Script -ne '2-sign-in') {
    $driver = New-Object Net.Sockets.TcpClient
    try { $driver.Connect('127.0.0.1', 27015) } catch {
        Stop-Here 'This needs Apple''s driver for the iPhone. To get it:', '',
            '  1. Install "Apple Devices" from the Microsoft Store: https://apps.microsoft.com/detail/9np83lwlpz9k',
            '  2. Open it once, and plug in your iPhone.',
            '  3. Open this file again.'
    } finally { $driver.Close() }
}

wsl.exe -d $all[0] --cd "$PSScriptRoot" -- sh "./$Script.sh"
exit $LASTEXITCODE
