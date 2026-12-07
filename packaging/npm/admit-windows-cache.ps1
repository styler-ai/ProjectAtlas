$ErrorActionPreference = 'Stop'
# Read the fixed request fields without autoloading PowerShell JSON cmdlets.
$root = [IO.Path]::GetFullPath([string]$env:PROJECTATLAS_CACHE_ROOT)
$key = [string]$env:PROJECTATLAS_CACHE_KEY
if ($root -cnotmatch '^[A-Za-z]:\\[^:]+\z' -or $key -cnotmatch '^[a-z0-9._-]+\z') {
    throw 'The Windows npm cache requires a local absolute path and an exact cache key.'
}
$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($root))
if ($drive.DriveType -notin @('Fixed', 'Removable') -or $drive.DriveFormat -notin @('NTFS', 'ReFS')) {
    throw 'The Windows npm cache requires a local filesystem with enforceable ownership.'
}
# Native realpath resolves DOS drive aliases. Reject a substituted directory
# that would otherwise hide physical ancestors from the ownership walk.
# Keep the drive's trailing separator out of native command-line parsing.
$env:PROJECTATLAS_CACHE_DRIVE_ROOT = $drive.Name
$physicalRoot = & ([string]$env:PROJECTATLAS_CACHE_NODE) -p "require('node:fs').realpathSync.native(process.env.PROJECTATLAS_CACHE_DRIVE_ROOT)"
if ($LASTEXITCODE -ne 0) {
    throw 'The Windows npm cache could not canonicalize the drive root.'
}
if ($physicalRoot -ine $drive.Name) {
    throw 'The Windows npm cache requires a physical drive root.'
}

$user = [Security.Principal.WindowsIdentity]::GetCurrent().User
$systemSid = 'S-1-5-18'
$adminSid = 'S-1-5-32-544'
$installerSid = 'S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464'
$trusted = @($user.Value, $systemSid, $adminSid, $installerSid)
$sections = [Security.AccessControl.AccessControlSections]::Owner -bor [Security.AccessControl.AccessControlSections]::Access
# Read, execute, synchronize and read-security. Only ancestors also permit
# FILE_ADD_SUBDIRECTORY on the directory itself.
$readMask = [Convert]::ToUInt32('A01200A9', 16)
$ancestorMask = $readMask -bor 4

function Read-Attributes([string]$path) {
    try {
        return [IO.File]::GetAttributes($path)
    } catch {
        $reason = $_.Exception.GetBaseException()
        if ($reason -is [IO.FileNotFoundException] -or $reason -is [IO.DirectoryNotFoundException]) {
            return $null
        }
        throw
    }
}

function Assert-Authority([string]$path, [IO.FileAttributes]$attributes, [bool]$directory, [bool]$managed) {
    $subdirectory = [IO.FileAttributes]::Directory
    if (($attributes -band [IO.FileAttributes]::ReparsePoint) -or
        ([bool]($attributes -band $subdirectory) -ne $directory)) {
        throw 'The Windows npm cache path contains an unsupported filesystem object.'
    }

    $security = if ($directory) {
        [IO.Directory]::GetAccessControl($path, $sections)
    } else {
        [IO.File]::GetAccessControl($path, $sections)
    }
    $descriptor = [Security.AccessControl.RawSecurityDescriptor]::new(
        $security.GetSecurityDescriptorBinaryForm(), 0
    )
    if ($null -eq $descriptor.Owner -or $descriptor.Owner.Value -notin $trusted -or
        $null -eq $descriptor.DiscretionaryAcl) {
        throw 'The Windows npm cache path has no trusted ownership or access-control list.'
    }

    $allowed = if ($managed) { $readMask } else { $ancestorMask }
    foreach ($ace in $descriptor.DiscretionaryAcl) {
        if ($ace -isnot [Security.AccessControl.CommonAce] -or $ace.IsCallback) {
            throw 'The Windows npm cache path has an unsupported access rule.'
        }
        if ($ace.AceType -eq [Security.AccessControl.AceType]::AccessDenied) { continue }
        if ($ace.AceType -ne [Security.AccessControl.AceType]::AccessAllowed) {
            throw 'The Windows npm cache path has an unsupported access rule.'
        }
        $sid = $ace.SecurityIdentifier.Value
        $inheritOnly = $ace.AceFlags -band [Security.AccessControl.AceFlags]::InheritOnly
        if ($sid -in $trusted -or $sid -eq 'S-1-3-4' -or
            ($inheritOnly -and (!$managed -or $sid -eq 'S-1-3-0'))) { continue }
        $access = [BitConverter]::ToUInt32([BitConverter]::GetBytes([int]$ace.AccessMask), 0)
        if (($access -band $allowed) -ne $access) {
            throw 'A weaker principal can change the Windows npm cache path.'
        }
    }
}

$ownedDirectory = [Security.AccessControl.DirectorySecurity]::new()
$ownedDirectory.SetAccessRuleProtection($true, $false)
$ownedDirectory.SetOwner($user)
$inheritance = [Security.AccessControl.InheritanceFlags]::ObjectInherit -bor [Security.AccessControl.InheritanceFlags]::ContainerInherit
foreach ($sid in @($user.Value, $systemSid, $adminSid)) {
    $rule = [Security.AccessControl.FileSystemAccessRule]::new(
        [Security.Principal.SecurityIdentifier]::new($sid),
        [Security.AccessControl.FileSystemRights]::FullControl,
        $inheritance,
        [Security.AccessControl.PropagationFlags]::None,
        [Security.AccessControl.AccessControlType]::Allow
    )
    $ownedDirectory.AddAccessRule($rule)
}

# Authorize each existing parent before creating an absent child. Creating
# with the explicit ACL never rewrites an existing directory's permissions.
$chain = [Collections.Generic.Stack[string]]::new()
for ($directory = $root; $null -ne $directory; $directory = [IO.Path]::GetDirectoryName($directory)) {
    $chain.Push($directory)
}
while ($chain.Count -gt 0) {
    $directory = $chain.Pop()
    $attributes = Read-Attributes $directory
    if ($null -eq $attributes) {
        [void][IO.Directory]::CreateDirectory($directory, $ownedDirectory)
        $attributes = Read-Attributes $directory
    }
    Assert-Authority $directory $attributes $true ($directory -ieq $root)
}

# A protected root keeps an admitted child stable. Treat foreign or unsafe
# existing slots as occupied and allow normal no-clobber repair elsewhere.
$blocked = [Collections.Generic.List[int]]::new()
for ($slot = 0; $slot -lt 32; $slot++) {
    $name = if ($slot -eq 0) { $key } else { "$key.repair-$slot" }
    $directory = [IO.Path]::Combine($root, $name)
    try {
        $attributes = Read-Attributes $directory
        if ($null -eq $attributes) { continue }
        Assert-Authority $directory $attributes $true $true
        foreach ($leaf in @('receipt.json', 'projectatlas.exe')) {
            $file = [IO.Path]::Combine($directory, $leaf)
            $attributes = Read-Attributes $file
            if ($null -ne $attributes) { Assert-Authority $file $attributes $false $true }
        }
    } catch {
        $blocked.Add($slot)
    }
}
[Console]::Out.WriteLine('[' + ($blocked.ToArray() -join ',') + ']')
