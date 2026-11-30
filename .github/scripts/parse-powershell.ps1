# Every PowerShell script under the folders given parses, read by the parser of PowerShell without running it (#334,
# docs/architecture.md 8). The job `lint` of the workflow `checks` runs it on packaging/, which nothing else reads before
# a run of `release`. None found is an error: the check would check nothing.
param([Parameter(Mandatory)][string[]]$Folders)
$ErrorActionPreference = 'Stop'

# -Filter *.ps1 would also take .ps1xml on Windows, where a pattern of three letters matches a longer extension.
$files = @(Get-ChildItem -Path $Folders -Recurse -File | Where-Object Extension -EQ '.ps1')
if ($files.Count -eq 0) {
    Write-Output "parse-powershell: no .ps1 file under $($Folders -join ', '), so nothing was checked"
    exit 1
}
$errors = 0
foreach ($file in $files) {
    $tokens = $null
    $found = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$found)
    foreach ($problem in $found) {
        $errors++
        Write-Output "$(Resolve-Path -Relative $file.FullName):$($problem.Extent.StartLineNumber):$($problem.Extent.StartColumnNumber): $($problem.Message)"
    }
}
if ($errors -gt 0) {
    Write-Output "parse-powershell: $errors error(s)"
    exit 1
}
Write-Output "parse-powershell: $($files.Count) files, no error"
