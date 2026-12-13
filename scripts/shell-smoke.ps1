# ASCII source keeps this script readable by both Windows PowerShell and pwsh.
param([Parameter(Mandatory)][string]$Sash)
$ErrorActionPreference = 'Stop'
$child = (Get-Command -Name python.exe -CommandType Application | Select-Object -First 1).Source
$fixture = Join-Path ([IO.Path]::GetTempPath()) ('sash-args-' + [guid]::NewGuid().ToString('N') + '.json')
$sample = @('', '{"key":"a b"}', 'end slash \', 'a\"b', '/api', 'a&b', '--json', [string][char]0x4e2d)
$source = 'import json,sys;print(json.dumps(sys.argv[1:]))'
$arguments = @('-I','-S','-c',$source) + $sample
$encoded = ConvertTo-Json -Compress -InputObject $arguments
try {
    [IO.File]::WriteAllText($fixture, $encoded, [Text.UTF8Encoding]::new($true))
    $reply = & $Sash run --no-store --json --args-file $fixture -- $child | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or $reply.code -ne 0) { throw 'Worker failed' }
    $actual = $reply.stdout.preview | ConvertFrom-Json
    if ($actual.Count -ne $sample.Count) { throw 'Argument count mismatch' }
    for ($i=0; $i -lt $sample.Count; $i++) {
        if ($actual[$i] -cne $sample[$i]) { throw "Mismatch at argument $i" }
    }
    Write-Host "PASS PowerShell $($PSVersionTable.PSVersion) verified $($sample.Count) arguments"
} finally {
    if (Test-Path -LiteralPath $fixture -PathType Leaf) { Remove-Item -LiteralPath $fixture -Force }
}
