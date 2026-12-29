# End-to-end test on temporary virtual disks only. Run elevated: e2e.ps1 -Work <empty folder>
# -Bootable uses the whole WinPE as the test system and keeps the disks, so that a virtual machine can start them.
param([Parameter(Mandatory)][string]$Work, [switch]$Bootable)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot '..\dist\AWBack.exe' | Resolve-Path
$wimlib = Join-Path $PSScriptRoot '..\dist\wimlib\wimlib-imagex.exe' | Resolve-Path
$winpe = "${env:ProgramFiles(x86)}\Windows Kits\10\Assessment and Deployment Kit\Windows Preinstallation Environment\amd64\en-us\winpe.wim"
New-Item -ItemType Directory -Force $Work | Out-Null
$log = Join-Path $Work 'log.txt'
$script:failed = 0
function Write-Log($t) { "$(Get-Date -Format HH:mm:ss) $t" | Out-File $log -Append -Encoding utf8 }
function Assert-That($name, $ok) { if ($ok) { Write-Log "PASS $name" } else { $script:failed++; Write-Log "FAIL $name" } }
function Invoke-Exe([string]$line, [string]$answer = 'no') {
    $a = $line -split ' '
    $ErrorActionPreference = 'Continue'
    $script:out = ($answer | & $exe @a 2>&1 | ForEach-Object { "$_" }) -join "`n"
    $script:code = $LASTEXITCODE
    $tail = $out -split '[\r\n]+' | Where-Object { $_.Trim() -and $_ -notmatch '% ?\)? ?done' } | Select-Object -Last 12
    Write-Log "AWBack $line -> $code"
    $tail | Out-File $log -Append -Encoding utf8
}
function New-Vhd($name, $mb) {
    $file = Join-Path $Work $name
    "create vdisk file=`"$file`" maximum=$mb type=fixed`nselect vdisk file=`"$file`"`nattach vdisk" | Out-File "$Work\dp.txt" -Encoding ascii
    diskpart /s "$Work\dp.txt" | Out-Null
    $n = (Get-DiskImage $file).Number
    if (-not $n -or (Get-Disk -Number $n).BusType -ne 'File Backed Virtual') { throw "bad virtual disk $name" }
    $n
}
function Get-Tree($root) {
    Get-ChildItem "$root\data" -Recurse -Force | Sort-Object FullName | ForEach-Object {
        $h = if ($_.PSIsContainer -or $_.LinkType -eq 'SymbolicLink') { "$($_.Target)" } else { (Get-FileHash -LiteralPath $_.FullName).Hash }
        "$($_.FullName.Substring(3))|$($_.Attributes)|$($_.LastWriteTimeUtc.Ticks)|$h|$((Get-Acl -LiteralPath $_.FullName).Sddl)"
    }
}
$vhds = 'src.vhd', 'dst.vhd', 'usb.vhd'
try {
    $fwBefore = (bcdedit /enum firmware) -join "`n"
    $size = if ($Bootable) { 5000 } else { 1000 }
    $src = New-Vhd 'src.vhd' $size; $dst = New-Vhd 'dst.vhd' $size; $usb = New-Vhd 'usb.vhd' 2000
    Write-Log "virtual disks: src=$src dst=$dst usb=$usb"

    # Source disk: EFI, small Windows tree (WinPE), and a neighbour partition that must survive.
    Initialize-Disk $src -PartitionStyle GPT
    New-Partition $src -Size 100MB -GptType '{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}' | Out-Null
    $espNo = (Get-Partition $src | Where-Object GptType -eq '{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}').PartitionNumber
    "select disk $src`nselect partition $espNo`nformat quick fs=fat32" | Out-File "$Work\dp.txt" -Encoding ascii
    diskpart /s "$Work\dp.txt" | Out-Null
    $s = (New-Partition $src -Size (($size - 100) * 0.8 * 1MB) -AssignDriveLetter).DriveLetter
    Format-Volume -DriveLetter $s -FileSystem NTFS -NewFileSystemLabel SRC | Out-Null
    $k = (New-Partition $src -UseMaximumSize -AssignDriveLetter).DriveLetter
    Format-Volume -DriveLetter $k -FileSystem NTFS -NewFileSystemLabel KEEP | Out-Null
    'neighbour' | Out-File "${k}:\keep.txt"
    if ($Bootable) { & $wimlib apply $winpe 1 "${s}:\" | Out-Null }
    else { & $wimlib extract $winpe 1 /Windows/Boot /Windows/System32/config /Windows/System32/bootstr.dll /Windows/System32/en-US/bootstr.dll.mui --dest-dir="${s}:\" --preserve-dir-structure | Out-Null }

    $d = New-Item -ItemType Directory "${s}:\data"
    $fa = -join [char[]](0x67E, 0x634, 0x62A, 0x6CC, 0x628, 0x627, 0x646)
    'persian' | Out-File "$d\$fa.txt"
    Set-Content "$d\ads.txt" 'main'; Set-Content "$d\ads.txt" 'hidden' -Stream extra
    New-Item -ItemType HardLink "$d\hard.txt" -Target "$d\ads.txt" | Out-Null
    New-Item -ItemType SymbolicLink "$d\sym.txt" -Target "$d\ads.txt" | Out-Null
    New-Item -ItemType Junction "$d\junction" -Target "${s}:\Windows" | Out-Null
    icacls "$d\$fa.txt" /inheritance:r /grant 'SYSTEM:F' 'Administrators:R' | Out-Null
    [IO.File]::WriteAllText("$d\db.mdf", 'AAAA')
    $stamp = (Get-Item "$d\db.mdf").LastWriteTimeUtc

    $bak = "$Work\bak"; $wim = "$bak\$env:COMPUTERNAME-$s.wim"
    Invoke-Exe "backup --source $s --to $bak --keep 2"
    Assert-That 'first backup' ($code -eq 0 -and (Test-Path $wim) -and -not (Test-Path "$wim.partial"))
    $size1 = (Get-Item $wim).Length

    # Same size and timestamp, other content, and the file is held open: must still be captured.
    [IO.File]::WriteAllText("$d\db.mdf", 'BBBB'); (Get-Item "$d\db.mdf").LastWriteTimeUtc = $stamp
    $lock = [IO.File]::Open("$d\db.mdf", 'Open', 'ReadWrite', 'None')
    Invoke-Exe "backup --source $s --to $bak --keep 2"
    $lock.Close()
    Assert-That 'second backup with a locked file' ($code -eq 0)
    $grow = (Get-Item $wim).Length - $size1
    Assert-That "second backup adds little ($([math]::Round($grow/1MB,1)) MB on $([math]::Round($size1/1MB)) MB)" ($grow -lt $size1 / 10)
    Invoke-Exe "backup --source $s --to $bak --keep 2"
    Invoke-Exe "list $wim"
    Assert-That 'keeps 2 backups' (($out -split "`n").Count -eq 2)
    $before = Get-Tree "${s}:"

    # Refusals. The answer is always "no", so nothing can be erased even if a check were missing.
    Invoke-Exe "backup --source $s --to ${s}:\x"; Assert-That 'refuses backup onto its source' ($code -ne 0)
    Invoke-Exe "restore --image $wim --index 2 --partition C --no-verify"; Assert-That 'refuses running Windows partition' ($code -ne 0 -and $out -match 'running Windows')
    Invoke-Exe "restore --image $wim --index 2 --disk 0 --no-verify"; Assert-That 'refuses running Windows disk' ($code -ne 0 -and $out -match 'running Windows')
    Invoke-Exe "usb --disk 0"; Assert-That 'usb refuses internal disk' ($code -ne 0 -and $out -match 'not a USB')
    Invoke-Exe "restore --image $wim --index 2 --partition $s --no-verify"; Assert-That 'wrong confirmation cancels' ($code -ne 0 -and (Test-Path "${s}:\data\db.mdf"))
    $bad = "$Work\bad-$s.wim"; Copy-Item $wim $bad
    $f = [IO.File]::OpenWrite($bad); $f.Position = [long]($f.Length / 2); $f.Write((New-Object byte[] 4096), 0, 4096); $f.Close()
    Invoke-Exe "restore --image $bad --index 2 --partition $s" -answer "ERASE $s"
    Assert-That 'damaged image is refused before erasing' ($code -ne 0 -and (Test-Path "${s}:\data\db.mdf"))
    Remove-Item $bad

    # Whole-disk restore.
    Invoke-Exe "restore --image $wim --index 2 --disk $dst" -answer "ERASE DISK $dst"
    Assert-That 'whole-disk restore' ($code -eq 0)
    $p = Get-Partition $dst | Where-Object { $_.Type -eq 'Basic' }
    $t = $p.DriveLetter
    Assert-That 'whole-disk content, ACL and times' (-not ($diff = Compare-Object $before (Get-Tree "${t}:")))
    if ($diff) { Write-Log ($diff | Out-String -Width 400) }
    Assert-That 'stream and hard link' ((Get-Content "${t}:\data\ads.txt" -Stream extra) -eq 'hidden' -and (fsutil hardlink list "${t}:\data\ads.txt").Count -eq 2)
    Assert-That 'content of the open file' ((Get-Content "${t}:\data\db.mdf") -eq 'BBBB')
    reg load HKLM\wbtest "${t}:\Windows\System32\config\SYSTEM" | Out-Null
    $v = (Get-ItemProperty HKLM:\wbtest\MountedDevices -ErrorAction SilentlyContinue).'\DosDevices\C:'
    [gc]::Collect(); reg unload HKLM\wbtest | Out-Null
    Assert-That 'C: points to the new partition' ($v -and (New-Object guid (, [byte[]]$v[8..23])) -eq [guid]$p.Guid)
    $e = Get-Partition $dst | Where-Object GptType -eq '{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}'
    Assert-That 'temporary EFI letter removed' (-not [int][char]$e.DriveLetter)
    $e | Add-PartitionAccessPath -AccessPath 'B:\'
    Assert-That 'boot files' ((Test-Path B:\EFI\Boot\bootx64.efi) -and (Test-Path B:\EFI\Microsoft\Boot\BCD))
    # The test tree is WinPE; this flag lets the boot test start it from a normal disk.
    bcdedit /store B:\EFI\Microsoft\Boot\BCD /set '{default}' winpe yes | Out-Null
    $e | Remove-PartitionAccessPath -AccessPath 'B:\'

    # Partition restore: the neighbour partition must stay.
    Set-Content "${s}:\data\db.mdf" 'broken'; Set-Content "${s}:\data\new.txt" 'later'
    Invoke-Exe "restore --image $wim --index 2 --partition $s --no-verify" -answer "ERASE $s"
    Assert-That 'partition restore' ($code -eq 0)
    Assert-That 'partition content' (-not (Compare-Object $before (Get-Tree "${s}:")))
    Assert-That 'neighbour partition untouched' ((Get-Content "${k}:\keep.txt") -eq 'neighbour')

    Invoke-Exe "compact $wim"; Assert-That 'compact' ($code -eq 0)
    Invoke-Exe "verify $wim"; Assert-That 'verify after compact' ($code -eq 0)

    Invoke-Exe "usb --disk $usb" -answer "ERASE DISK $usb"
    $u = (Get-Partition $usb).DriveLetter
    Assert-That 'recovery disk' ($code -eq 0 -and (Test-Path "${u}:\EFI\Boot\bootx64.efi") -and (Test-Path "${u}:\sources\boot.wim"))
    if ($Bootable) { New-Item -ItemType Directory "${k}:\Backup" | Out-Null; Copy-Item $wim "${k}:\Backup\PC-C.wim" }
    Assert-That 'this computer''s firmware boot entries unchanged' ($fwBefore -eq ((bcdedit /enum firmware) -join "`n"))
} catch { $script:failed++; Write-Log "ERROR $_ $($_.ScriptStackTrace)" }
finally {
    foreach ($n in $vhds) { if (Test-Path "$Work\$n") { Dismount-DiskImage "$Work\$n" -ErrorAction SilentlyContinue | Out-Null; if (-not $Bootable) { Remove-Item "$Work\$n" } } }
    Write-Log "DONE failed=$failed"
}
