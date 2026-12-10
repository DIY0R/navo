# navo — установка одной командой:
#   irm https://raw.githubusercontent.com/DIY0R/navo/main/install.ps1 | iex
# Ставит последнюю версию в %LOCALAPPDATA%\Programs\navo, добавляет в PATH,
# создаёт ярлык в меню «Пуск» и профиль в Windows Terminal. Права администратора не нужны.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$repo = 'DIY0R/navo'
$dest = Join-Path $env:LOCALAPPDATA 'Programs\navo'
$headers = @{ 'User-Agent' = 'navo-installer' }

function Say($text) { Write-Host "  $text" }

Write-Host ''
Say 'navo — ищу последнюю версию…'
$rel = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest" -Headers $headers
$asset = $rel.assets | Where-Object { $_.name -like '*x86_64-pc-windows-msvc.zip' } | Select-Object -First 1
if (-not $asset) { throw "В релизе $($rel.tag_name) нет архива для Windows." }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ('navo-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $zip = Join-Path $tmp $asset.name
    Say "Скачиваю $($asset.name)…"
    Invoke-WebRequest $asset.browser_download_url -OutFile $zip -Headers $headers -UseBasicParsing

    $sums = $rel.assets | Where-Object { $_.name -eq 'SHA256SUMS.txt' } | Select-Object -First 1
    if ($sums) {
        $list = (Invoke-WebRequest $sums.browser_download_url -Headers $headers -UseBasicParsing).Content
        if ($list -is [byte[]]) { $list = [Text.Encoding]::UTF8.GetString($list) }
        $line = ($list -split "`n") | Where-Object { $_ -match [regex]::Escape($asset.name) } | Select-Object -First 1
        if ($line) {
            $expected = ($line -split '\s+')[0].ToLower()
            $actual = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
            if ($expected -ne $actual) { throw 'Контрольная сумма не совпала, установка остановлена.' }
            Say 'Контрольная сумма совпала.'
        }
    }

    if (Get-Process -Name navo -ErrorAction SilentlyContinue) {
        throw 'navo сейчас запущен. Закройте его и запустите установку ещё раз.'
    }

    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Expand-Archive -Path $zip -DestinationPath $dest -Force
    $exe = Join-Path $dest 'navo.exe'

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not $userPath) { $userPath = '' }
    if (($userPath -split ';') -notcontains $dest) {
        $newPath = (($userPath.TrimEnd(';')) + ';' + $dest).TrimStart(';')
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        $env:Path = "$env:Path;$dest"
        Say 'Добавил navo в PATH.'
    }

    $programs = [Environment]::GetFolderPath('Programs')
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut((Join-Path $programs 'navo.lnk'))
    $link.TargetPath = $exe
    $link.IconLocation = (Join-Path $dest 'navo.ico')
    $link.Description = 'Терминальный плеер для Яндекс Музыки и Spotify'
    $link.Save()

    try { & $exe terminal-profile install | Out-Null } catch { }

    Write-Host ''
    Say "Готово: navo $($rel.tag_name)."
    Say 'Запустите navo из меню «Пуск» или командой navo в новом окне терминала.'
    Write-Host ''
}
finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
