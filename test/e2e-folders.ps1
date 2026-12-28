# Test of folder backups, exclusions and removal of old backups on one small virtual disk. Run elevated:
# e2e-folders.ps1 -Work <empty folder>. It also works inside the Claude app, unlike e2e.ps1 (no boot files here).
param([Parameter(Mandatory)][string]$Work)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot '..\dist\wimback.exe' | Resolve-Path
New-Item -ItemType Directory -Force $Work | Out-Null
$log = Join-Path $Work 'log.txt'
$script:failed = 0
function Write-Log($t) { "$(Get-Date -Format HH:mm:ss) $t" | Out-File $log -Append -Encoding utf8 }
function Assert-That($name, $ok) { if ($ok) { Write-Log "PASS $name" } else { $script:failed++; Write-Log "FAIL $name" } }
function Invoke-Exe([string[]]$a, [string]$answer = 'no') {
    $ErrorActionPreference = 'Continue'
    $script:out = ($answer | & $exe @a 2>&1 | ForEach-Object { "$_" }) -join "`n"
    $script:code = $LASTEXITCODE
    Write-Log "wimback $a -> $code"
    $out -split '[\r\n]+' | Where-Object { $_.Trim() -and $_ -notmatch '% ?\)? ?done' } | Select-Object -Last 8 | Out-File $log -Append -Encoding utf8
}
$vhd = Join-Path $Work 'src.vhd'
$task = 'wimback WbTest'
try {
    "create vdisk file=`"$vhd`" maximum=600 type=fixed`nselect vdisk file=`"$vhd`"`nattach vdisk" | Out-File "$Work\dp.txt" -Encoding ascii
    diskpart /s "$Work\dp.txt" | Out-Null
    $n = (Get-DiskImage $vhd).Number
    if (-not $n -or (Get-Disk -Number $n).BusType -ne 'File Backed Virtual') { throw 'bad virtual disk' }
    Initialize-Disk $n -PartitionStyle GPT
    $s = (New-Partition $n -UseMaximumSize -AssignDriveLetter).DriveLetter
    Format-Volume -DriveLetter $s -FileSystem NTFS -NewFileSystemLabel WBTEST | Out-Null

    $fa = -join [char[]](0x67E, 0x631, 0x648, 0x698, 0x647)
    New-Item -ItemType Directory "${s}:\a\$fa x\node_modules\m", "${s}:\b\Temp", "${s}:\other" | Out-Null
    Set-Content "${s}:\a\$fa x\keep.txt" 'one'; Set-Content "${s}:\a\$fa x\skip.tmp" 'x'; Set-Content "${s}:\a\$fa x\node_modules\m\skip.js" 'x'
    Set-Content "${s}:\b\Temp\t.txt" 't'; Set-Content "${s}:\b\locked.db" 'open'; Set-Content "${s}:\other\no.txt" 'x'
    $data = New-Object byte[] 20MB; (New-Object Random 1).NextBytes($data); [IO.File]::WriteAllBytes("${s}:\b\big.bin", $data)

    $bak = "$Work\bak"; $wim = "$bak\$env:COMPUTERNAME-WbTest.wim"
    $plan = "--to=$bak", '--name=WbTest', "--folder=${s}:\a\$fa x", "--folder=${s}:\b", '--exclude=*.tmp', '--exclude=node_modules'
    $lock = [IO.File]::Open("${s}:\b\locked.db", 'Open', 'ReadWrite', 'None')
    Invoke-Exe (@('backup') + $plan + '--keep=1', '--compact')
    Assert-That 'folder backup with an open file' ($code -eq 0 -and (Test-Path $wim))
    $size1 = (Get-Item $wim).Length
    Invoke-Exe @('extract', $wim, '--index=1', "--to=$Work\out", "\$s")
    $files = (Get-ChildItem "$Work\out" -Recurse -File | ForEach-Object { $_.FullName.Substring("$Work\out\".Length) } | Sort-Object) -join '|'
    $want = ("$s\a\$fa x\keep.txt", "$s\b\big.bin", "$s\b\locked.db", "$s\b\Temp\t.txt" | Sort-Object) -join '|'
    Assert-That 'only the wanted files are in it' ($files -eq $want)
    Assert-That 'content of the open file' ((Get-Content "$Work\out\$s\b\locked.db") -eq 'open')
    $lock.Close()

    # The big file is replaced, so the space of the first backup has to come back.
    (New-Object Random 2).NextBytes($data); [IO.File]::WriteAllBytes("${s}:\b\big.bin", $data)
    Invoke-Exe (@('backup') + $plan + '--keep=1', '--compact')
    $size2 = (Get-Item $wim).Length
    Assert-That "old backup removed and its space freed ($size1 -> $size2)" ($code -eq 0 -and $size2 -lt $size1 * 1.1)
    Invoke-Exe @('list', $wim); Assert-That 'one backup is left' (($out -split "`n").Count -eq 1)
    Invoke-Exe (@('backup') + $plan + '--keep-days=7')
    Invoke-Exe @('list', $wim); Assert-That 'backups of the last days stay' (($out -split "`n").Count -eq 2)
    $last = Get-Content "$bak\wimback.log" -Encoding utf8 | Select-Object -Index 1
    Assert-That 'log has the numbers' ($last -match 'WbTest: OK, \d+ s, data \d+, added \d+, freed \d{8,}$')

    Invoke-Exe @('backup', "--to=${s}:\b\x", '--name=WbTest', "--folder=${s}:\b"); Assert-That 'refuses a destination inside a source folder' ($code -ne 0 -and -not (Test-Path "${s}:\b\x"))
    Invoke-Exe (@('backup') + $plan + "--exclude=${s}:\b\Temp"); Assert-That 'refuses a path with several folders' ($code -ne 0)
    Invoke-Exe @('backup', "--to=$bak", '--name=WbTest', "--folder=${s}:\gone"); Assert-That 'refuses a missing folder' ($code -ne 0)
    Invoke-Exe @('restore', "--image=$wim", '--index=1', "--partition=$s") "ERASE $s"
    Assert-That 'folders are not restored as a drive' ($code -ne 0 -and (Test-Path "${s}:\other\no.txt"))

    # A whole drive with a path left out, and back again.
    Invoke-Exe @('backup', "--to=$bak", "--source=$s", "--exclude=${s}:\b\Temp\*")
    Assert-That 'drive backup' ($code -eq 0)
    Invoke-Exe @('restore', "--image=$bak\$env:COMPUTERNAME-$s.wim", '--index=1', "--partition=$s") "ERASE $s"
    Assert-That 'drive restore' ($code -eq 0 -and (Test-Path "${s}:\other\no.txt") -and (Test-Path "${s}:\a\$fa x\skip.tmp"))
    Assert-That 'only the named path was left out' ((Test-Path "${s}:\b\Temp") -and -not (Test-Path "${s}:\b\Temp\t.txt"))

    Invoke-Exe (@('schedule') + $plan + '--time=03:00', '--time=15:01', '--day=SAT', '--day=TUE', '--wake')
    Assert-That 'task created' ($code -eq 0 -and (Get-ScheduledTask $task).Triggers.Count -eq 2 -and (Get-ScheduledTask $task).Settings.WakeToRun)
    Invoke-Exe @('unschedule', '--name=WbTest')
    Assert-That 'task removed' ($code -eq 0 -and -not (Get-ScheduledTask $task -ErrorAction SilentlyContinue))
    Assert-That 'no temporary files left' (-not (Get-ChildItem $env:TEMP -Filter 'wimback-*.txt') -and -not (Get-ChildItem $env:TEMP -Filter 'wimback-*.xml'))
} catch { $script:failed++; Write-Log "ERROR $_ $($_.ScriptStackTrace)" }
finally {
    Dismount-DiskImage $vhd -ErrorAction SilentlyContinue | Out-Null
    Remove-Item $vhd -ErrorAction SilentlyContinue
    Write-Log "DONE failed=$failed"
}
