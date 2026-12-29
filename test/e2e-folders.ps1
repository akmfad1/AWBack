# Test of folder backups, exclusions and removal of old backups on one small virtual disk. Run elevated:
# e2e-folders.ps1 -Work <empty folder>. It also works inside the Claude app, unlike e2e.ps1 (no boot files here).
param([Parameter(Mandatory)][string]$Work)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot '..\dist\AWBack.exe' | Resolve-Path
New-Item -ItemType Directory -Force $Work | Out-Null
$log = Join-Path $Work 'log.txt'
$script:failed = 0
function Write-Log($t) { "$(Get-Date -Format HH:mm:ss) $t" | Out-File $log -Append -Encoding utf8 }
function Assert-That($name, $ok) { if ($ok) { Write-Log "PASS $name" } else { $script:failed++; Write-Log "FAIL $name" } }
function Invoke-Exe([string[]]$a, [string]$answer = 'no') {
    $ErrorActionPreference = 'Continue'
    $script:out = ($answer | & $exe @a 2>&1 | ForEach-Object { "$_" }) -join "`n"
    $script:code = $LASTEXITCODE
    Write-Log "AWBack $a -> $code"
    $out -split '[\r\n]+' | Where-Object { $_.Trim() -and $_ -notmatch '% ?\)? ?done' } | Select-Object -Last 8 | Out-File $log -Append -Encoding utf8
}
# Windows PowerShell does not escape quotes in arguments, so here it is done for it.
function Invoke-Native([string[]]$a) {
    $line = ($a | ForEach-Object { '"' + ($_ -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"' }) -join ' '
    $p = Start-Process $exe $line -Wait -PassThru -NoNewWindow -RedirectStandardOutput "$Work\o.txt" -RedirectStandardError "$Work\e.txt"
    $script:code = $p.ExitCode
    $script:out = (Get-Content "$Work\o.txt", "$Work\e.txt" -Encoding utf8) -join "`n"
    Write-Log "AWBack $line -> $code"
}
# The window that shows a message must not open the list of backups of the real one (N-008, N-024).
$env:LOCALAPPDATA = "$Work\window"; $env:WEBVIEW2_USER_DATA_FOLDER = "$Work\window"
$vhd = Join-Path $Work 'src.vhd'
$vhd2 = Join-Path $Work 'other.vhd'
$task = 'AWBack WbTest'
$pcLog = "$env:ProgramData\AWBack\AWBack.log"
Add-Type -Namespace Wb -Name Win -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr after, string c, string t);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int i);
'@
# The message about a failed backup; closes it so that the next check starts without one. The main window has
# the same title, but only the message stays on top (style 8).
function Test-Message {
    foreach ($try in 1..20) {
        Start-Sleep -Milliseconds 500
        $h = [IntPtr]::Zero
        while (($h = [Wb.Win]::FindWindowExW(0, $h, 'Tauri Window', 'AWBack')) -ne [IntPtr]::Zero) {
            if ([Wb.Win]::IsWindowVisible($h) -and ([Wb.Win]::GetWindowLongW($h, -20) -band 8)) { [Wb.Win]::PostMessageW($h, 0x10, 0, 0) | Out-Null; return $true }
        }
    }
    return $false
}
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
    # Its folder appears only after the first try. It runs beside the other tests, because it waits a minute.
    $late = Start-Process $exe "backup `"--to=$Work\late`" --name=WbLate --folder=${s}:\late --retry=1 --retry-wait=1 --low-priority" -PassThru -NoNewWindow -RedirectStandardOutput "$Work\late.txt"
    $lateHandle = $late.Handle # without it, the exit code is lost
    while ((Get-Content "$Work\late.txt" -Raw) -notmatch 'Trying again') { Start-Sleep -Milliseconds 200 }
    $latePriority = (Get-Process -Id $late.Id).PriorityClass
    New-Item -ItemType Directory "${s}:\late" | Out-Null; Set-Content "${s}:\late\x.txt" 'x'

    $lock = [IO.File]::Open("${s}:\b\locked.db", 'Open', 'ReadWrite', 'None')
    Invoke-Exe (@('backup') + $plan + '--keep=1', '--compact')
    Assert-That 'folder backup with an open file' ($code -eq 0 -and (Test-Path $wim))
    Assert-That 'the snapshot is our own, with SQL Server' ($out -notmatch 'WARNING: (?!.*same physical disk)')
    $size1 = (Get-Item $wim).Length
    Invoke-Exe @('extract', $wim, '--index=1', "--to=$Work\out", "\$s")
    $files = (Get-ChildItem "$Work\out" -Recurse -File | ForEach-Object { $_.FullName.Substring("$Work\out\".Length) } | Sort-Object) -join '|'
    $want = ("$s\a\$fa x\keep.txt", "$s\b\big.bin", "$s\b\locked.db", "$s\b\Temp\t.txt" | Sort-Object) -join '|'
    Assert-That 'only the wanted files are in it' ($files -eq $want)
    Assert-That 'content of the open file' ((Get-Content "$Work\out\$s\b\locked.db") -eq 'open')
    $lock.Close()

    # From here on every connected disk starts a run. There is a backup of today, so it changes nothing.
    Invoke-Exe (@('schedule') + $plan + '--on=connect', '--on=logon', '--on=lock')
    Assert-That 'task for events created' ($code -eq 0 -and (Get-ScheduledTask $task).Triggers.Count -eq 3 -and (Get-ScheduledTask $task).Actions.Arguments -match '--if-due$')
    "create vdisk file=`"$vhd2`" maximum=20 type=fixed`nselect vdisk file=`"$vhd2`"`nattach vdisk" | Out-File "$Work\dp.txt" -Encoding ascii
    $attached = Get-Date
    diskpart /s "$Work\dp.txt" | Out-Null

    # The big file is replaced, so the space of the first backup has to come back.
    (New-Object Random 2).NextBytes($data); [IO.File]::WriteAllBytes("${s}:\b\big.bin", $data)
    Invoke-Exe (@('backup') + $plan + '--keep=1', '--compact')
    $size2 = (Get-Item $wim).Length
    Assert-That "old backup removed and its space freed ($size1 -> $size2)" ($code -eq 0 -and $size2 -lt $size1 * 1.1)
    Invoke-Exe @('list', $wim); Assert-That 'one backup is left' (($out -split "`n").Count -eq 1)
    Invoke-Exe (@('backup') + $plan + '--keep-days=7')
    Invoke-Exe @('list', $wim); Assert-That 'backups of the last days stay' (($out -split "`n").Count -eq 2)
    $last = Get-Content "$bak\AWBack.log" -Encoding utf8 | Select-Object -Index 1
    Assert-That 'log has the numbers' ($last -match 'WbTest: OK, \d+ s, data \d+, added \d+, freed \d{8,}$')

    # Three more 20 MB files, of which only two fit under the limit; the second backup has the data of the first.
    $first = (& $exe list $wim | Select-Object -First 1) -replace '^\s*1\s+(\S+ \S+).*', '$1'
    foreach ($seed in 3, 4) {
        Start-Sleep 1 # a backup is named after its second
        (New-Object Random $seed).NextBytes($data); [IO.File]::WriteAllBytes("${s}:\b\big.bin", $data)
        Invoke-Exe (@('backup') + $plan + '--keep=9', '--keep-first', $(if ($seed -eq 4) { '--max-size=45' }) | Where-Object { $_ })
    }
    $size3 = (Get-Item $wim).Length
    Assert-That "file is kept under the limit ($size3)" ($code -eq 0 -and $size3 -le 45MB -and $size3 -gt 35MB)
    Invoke-Exe @('list', $wim); Assert-That 'the first and the newest backup are left' (($out -split "`n").Count -eq 2 -and $out -match [regex]::Escape($first))
    Start-Sleep 1
    Invoke-Exe (@('backup') + $plan + '--keep=9', '--max-size=1')
    Invoke-Exe @('list', $wim); Assert-That 'the newest backup stays over the limit' (($out -split "`n").Count -eq 1)

    $gone = [char[]](90..68) | Where-Object { -not (Test-Path "${_}:\") } | Select-Object -First 1
    $noDisk = 'backup', "--to=${gone}:\x", '--name=WbTest', "--folder=${s}:\b"
    Invoke-Exe ($noDisk + '--notify')
    Assert-That 'a missing backup disk is in the log of this computer' ($code -ne 0 -and (Get-Content $pcLog -Encoding utf8 | Select-Object -Last 1) -match "WbTest: FAILED: drive ${gone}: was not found$")
    Assert-That 'a message is shown' (Test-Message)
    Invoke-Exe ($noDisk + '--notify')
    Assert-That 'one message a day is enough' (-not (Test-Message))
    $lines = @(Get-Content $pcLog).Count
    Invoke-Exe ($noDisk + '--if-due'); Assert-That 'a run on an event needs the backup disk' ($code -eq 0 -and @(Get-Content $pcLog).Count -eq $lines)
    Invoke-Exe (@('backup') + $plan + '--if-due'); Assert-That 'a run on an event is made once a day' ($code -eq 0 -and @(Get-Content $pcLog).Count -eq $lines)

    # Commands. The quotes and the & have to reach cmd as they are.
    Start-Sleep 1
    $before = "--before=echo `"a & b`">`"${s}:\b\dump 1.txt`""; $after = "--after=echo done>`"$Work\after 1.txt`""
    Invoke-Native (@('backup') + $plan + $before + $after)
    Assert-That 'both commands ran' ($code -eq 0 -and (Test-Path "$Work\after 1.txt"))
    Invoke-Exe @('list', $wim); $newest = ($out -split "`n").Count
    Invoke-Exe @('extract', $wim, "--index=$newest", "--to=$Work\dump", "\$s\b\dump 1.txt")
    Assert-That 'the backup has what the first command wrote' ((Get-ChildItem "$Work\dump" -Recurse -File | Get-Content) -eq '"a & b"')
    Remove-Item "$Work\after 1.txt"
    Invoke-Native (@('backup') + $plan + '--before=exit 3' + $after)
    Assert-That 'no backup after a failed command, but the second one ran' ($code -ne 0 -and $out -match 'before the backup failed' -and (Test-Path "$Work\after 1.txt"))
    Invoke-Exe @('list', $wim); Assert-That 'no backup was added' (($out -split "`n").Count -eq $newest)
    Start-Sleep 1
    Invoke-Native (@('backup') + $plan + '--after=exit 4')
    Assert-That 'a failed second command is reported' ($code -ne 0 -and (Get-Content $pcLog -Encoding utf8 | Select-Object -Last 1) -match 'FAILED: the backup is good, but the command after it failed: exit code: 4$')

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

    # The same drive under a name of its own, next to the backup that goes by the letter.
    $named = "$bak\$env:COMPUTERNAME-Wb disk.wim"
    Invoke-Exe @('backup', "--to=$bak", "--source=$s", '--name=Wb disk', '--compression=none')
    $info = & (Join-Path (Split-Path $exe) 'wimlib\wimlib-imagex.exe') info $named
    Assert-That 'a drive with a name, not compressed' ($code -eq 0 -and "$info" -match 'Compression:\s+None' -and "$info" -match "Description:\s+${s}: of ")
    foreach ($i in 1, 2) { Start-Sleep 1; Invoke-Exe @('backup', "--to=$bak", "--source=$s", '--name=Wb disk', '--no-verify') }
    $newest = (& $exe list $named | Select-Object -Last 1) -replace '^\s*3\s+(\S+ \S+).*', '$1'
    Invoke-Exe @('delete', $named, '--index=1', '--index=2')
    Invoke-Exe @('list', $named); Assert-That 'two backups removed at once, the newest is left' (($out -split "`n").Count -eq 1 -and $out -match [regex]::Escape($newest))

    # Another name on the same drive, with the schedule and the log; then another drive.
    $time = '--time=03:00'; $task2 = 'AWBack Wb new'; $wim2 = "$bak\$env:COMPUTERNAME-Wb new.wim"
    Invoke-Exe @('schedule', "--to=$bak", "--source=$s", '--name=Wb disk', $time)
    Invoke-Exe @('move', "--from=$named", "--to=$bak", "--source=$s", '--name=Wb new', $time, '--retry=2')
    Assert-That 'renamed file and schedule' ($code -eq 0 -and (Test-Path $wim2) -and -not (Test-Path $named) -and (Get-ScheduledTask $task2).Actions.Arguments -match '"--name=Wb new".* --retry=2 ' -and -not (Get-ScheduledTask 'AWBack Wb disk' -ErrorAction SilentlyContinue))
    $lines = Get-Content $pcLog -Encoding utf8
    Assert-That 'renamed in the log' (@($lines -match ' Wb new: OK').Count -eq 3 -and -not ($lines -match ' Wb disk: '))
    Invoke-Exe @('move', "--from=$wim2", "--to=$bak", '--name=WbTest', "--folder=${s}:\b")
    Assert-That 'refuses a name that is taken' ($code -ne 0 -and (Test-Path $wim2) -and $out -match 'already exists')
    $hash = (Get-FileHash $wim2).Hash; $moved = "${s}:\moved\$env:COMPUTERNAME-WbMoved.wim"
    Invoke-Exe @('move', "--from=$wim2", "--to=${s}:\moved", '--name=WbMoved', "--folder=${s}:\b", $time)
    Assert-That 'moved to another drive' ($code -eq 0 -and -not (Test-Path $wim2) -and (Get-FileHash $moved).Hash -eq $hash -and (Get-ScheduledTask 'AWBack WbMoved').Actions.Arguments -match 'moved')
    Invoke-Exe @('discard', $moved) 'no'
    Assert-That 'nothing is deleted without the word' ($code -ne 0 -and (Test-Path $moved) -and (Get-ScheduledTask 'AWBack WbMoved'))
    Invoke-Exe @('discard', $moved) 'DELETE'
    Assert-That 'file and schedule deleted' ($code -eq 0 -and -not (Test-Path $moved) -and -not (Get-ScheduledTask 'AWBack WbMoved' -ErrorAction SilentlyContinue))
    $late.WaitForExit()
    Assert-That "the second try succeeded, with low priority ($latePriority)" ($late.ExitCode -eq 0 -and $latePriority -eq 'BelowNormal' -and (Test-Path "$Work\late\$env:COMPUTERNAME-WbLate.wim"))

    # rclone plays the S3 storage. Another ProgramData keeps the real storage and log out of it.
    New-Item -ItemType Directory -Force "$Work\s3\bucket", "$Work\pd" | Out-Null
    $rclone = Join-Path (Split-Path $exe) 'cloud\rclone.exe'
    $storage = Start-Process $rclone "serve s3 `"$Work\s3`" --addr 127.0.0.1:9187 --auth-key testkey,testsecret" -PassThru -WindowStyle Hidden
    $programData = $env:ProgramData
    try {
        $env:ProgramData = "$Work\pd"
        Start-Sleep 2
        Invoke-Exe @('cloud', 'connect', 's3', '--endpoint=http://127.0.0.1:9187', '--bucket=bucket', '--key-id=testkey') "testsecret`ntest-only-1"
        Assert-That 'cloud storage connected' ($code -eq 0)
        $cloudPlan = "--to=$Work\cloudbak", '--name=WbCloud', "--folder=${s}:\b", '--cloud'
        Invoke-Exe (@('backup') + $cloudPlan)
        Assert-That 'backup sent to the cloud' ($code -eq 0 -and (Get-Content "$Work\pd\AWBack\AWBack.log" -Encoding utf8 | Select-Object -Last 1) -match 'OK, .*, sent [1-9]\d+$')
        Invoke-Exe @('cloud', 'list')
        $id = ($out.Trim() -split '\s+')[0]
        Invoke-Exe @('cloud', 'get', $id, "--to=$Work\cloudback")
        $name = "$env:COMPUTERNAME-WbCloud.wim"
        Assert-That 'the copy from the cloud is the same' ($code -eq 0 -and (Get-FileHash "$Work\cloudbak\$name").Hash -eq (Get-FileHash "$Work\cloudback\$name").Hash)
        Invoke-Exe @('cloud', 'disconnect', 's3')
        Invoke-Exe (@('backup') + $cloudPlan)
        Assert-That 'a backup that was not sent is reported, but stays' ($code -ne 0 -and $out -match 'the backup is good, but it was not sent to the cloud')
    } finally {
        $env:ProgramData = $programData
        Stop-Process $storage
    }

    while (((Get-Date) - $attached).TotalSeconds -lt 45) { Start-Sleep 1 }
    $info = Get-ScheduledTaskInfo $task
    Assert-That "the connected disk started the task ($($info.LastTaskResult))" ($info.LastRunTime -gt $attached.AddSeconds(-1) -and $info.LastTaskResult -eq 0)
    Invoke-Exe (@('schedule') + $plan + '--time=03:00', '--time=15:01', '--day=SAT', '--day=TUE', '--wake')
    Assert-That 'task created' ($code -eq 0 -and (Get-ScheduledTask $task).Triggers.Count -eq 2 -and (Get-ScheduledTask $task).Settings.WakeToRun)
    Invoke-Exe @('unschedule', '--name=WbTest')
    Assert-That 'task removed' ($code -eq 0 -and -not (Get-ScheduledTask $task -ErrorAction SilentlyContinue))
    Assert-That 'no temporary files left' (-not (Get-ChildItem $env:TEMP -Filter 'AWBack-*.txt') -and -not (Get-ChildItem $env:TEMP -Filter 'AWBack-*.xml'))
} catch { $script:failed++; Write-Log "ERROR $_ $($_.ScriptStackTrace)" }
finally {
    Get-ScheduledTask 'AWBack Wb*' -ErrorAction SilentlyContinue | Unregister-ScheduledTask -Confirm:$false
    foreach ($file in $vhd, $vhd2) {
        Dismount-DiskImage $file -ErrorAction SilentlyContinue | Out-Null
        Remove-Item $file -ErrorAction SilentlyContinue
    }
    if ($s -and (Test-Path $pcLog)) {
        $lines = @(Get-Content $pcLog -Encoding utf8 | Where-Object { $_ -notmatch "^\S+ \S+ (Wb[\w ]+|$s): " })
        [IO.File]::WriteAllLines($pcLog, $lines)
    }
    Write-Log "DONE failed=$failed"
}
