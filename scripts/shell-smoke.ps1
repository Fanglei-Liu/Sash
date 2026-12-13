# ASCII source keeps this script readable by both Windows PowerShell and pwsh.
param([Parameter(Mandatory)][string]$Sash)
$ErrorActionPreference = 'Stop'
$child = (Get-Command -Name python.exe -CommandType Application | Select-Object -First 1).Source
$fixture = Join-Path ([IO.Path]::GetTempPath()) ('sash-args-' + [guid]::NewGuid().ToString('N') + '.json')
$sample = @('', '{"key":"a b"}', 'end slash \', 'a\"b', '/api', 'a&b', '--json', [string][char]0x4e2d, '-Clinker-flavor=ld.lld', '$(not-a-command)', '%PATH%', '?')
$source = 'import json,sys;print(json.dumps(sys.argv[1:]))'
$arguments = @('-I','-S','-c',$source) + $sample
ConvertTo-Json -InputObject $arguments -Compress | Out-File -LiteralPath $fixture -Encoding UTF8 -NoClobber
try {
    $reply = & $Sash run --no-store --json --args-file $fixture -- $child | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or $reply.code -ne 0) { throw 'Worker failed' }
    $actual = $reply.stdout.preview | ConvertFrom-Json
    if ($actual.Count -ne $sample.Count) { throw 'Argument count mismatch' }
    for ($i=0; $i -lt $sample.Count; $i++) {
        if ($actual[$i] -cne $sample[$i]) { throw "Mismatch at argument $i" }
    }
    $original = $OutputEncoding
    $piped = & {
        $OutputEncoding = [Text.UTF8Encoding]::new($true)
        ConvertTo-Json -InputObject $arguments -Compress |
            & $Sash run --no-store --json --args-stdin -- $child | ConvertFrom-Json
    }
    if ($LASTEXITCODE -ne 0 -or $piped.code -ne 0) {
        $sashExit = $LASTEXITCODE
        $header = & {
            $OutputEncoding = [Text.UTF8Encoding]::new($true)
            ConvertTo-Json -InputObject $arguments -Compress |
                & $child -I -S -c 'import sys; print(sys.stdin.buffer.read()[:5].hex())'
        }
        throw "Piped worker failed, Sash $sashExit, child $($piped.code), header $header, error $($piped.error)"
    }
    if ($piped.stdout.preview -cne $reply.stdout.preview) { throw 'Piped arguments differ from file' }
    if (![Object]::ReferenceEquals($original, $OutputEncoding)) { throw 'Output encoding leaked' }
    Write-Host "PASS PowerShell $($PSVersionTable.PSVersion) verified $($sample.Count) arguments by file and pipe"

    # Record the two controls. Their behavior depends on the shell and mode.
    $direct = & $child -I -S -c $source @sample | ConvertFrom-Json
    $wrapped = & $Sash run --no-store --json -- $child -I -S -c $source @sample | ConvertFrom-Json
    $positional = $wrapped.stdout.preview | ConvertFrom-Json
    foreach ($label in @('direct', 'positional')) {
        $values = if ($label -eq 'direct') { $direct } else { $positional }
        $same = $values.Count -eq $sample.Count
        for ($i = 0; $same -and $i -lt $sample.Count; $i++) {
            $same = $values[$i] -ceq $sample[$i]
        }
        Write-Host "CONTROL $label count=$($values.Count) exact=$same"
    }
} finally {
    if (Test-Path -LiteralPath $fixture -PathType Leaf) { Remove-Item -LiteralPath $fixture -Force }
}
