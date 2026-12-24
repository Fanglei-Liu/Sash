#Requires -Version 7.0
<#
.SYNOPSIS
Build, stage, and smoke-test the Windows x86_64 release archive.
.DESCRIPTION
Use a normal TEMP directory on a fixed local drive outside any repository.
It must support the private Windows path preview.
.PARAMETER SkipBuild
Reuse the paired executables from a previous package build. Cargo, Git 2.45+, Node.js 20+ and Python 3.9+ are still required.
.PARAMETER CheckLinks
Exercise temporary directory junctions and available symlinks on the extracted binary.
.PARAMETER CheckRust
Also compile and run failing Rust tests with rustc and the default linker.
#>
[CmdletBinding()]
param([switch] $SkipBuild, [switch] $CheckLinks, [switch] $CheckRust)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $IsWindows) { throw 'Run package.ps1 on Windows to test the packaged executable.' }

function Invoke-SashExample {
    param(
        [string] $Executable, [string] $Workspace, [string] $State,
        [string[]] $Arguments, [int] $ExpectedExit = 0
    )

    # Isolate state and cwd in the child, independent of the caller's settings.
    $start = [Diagnostics.ProcessStartInfo]::new($Executable)
    $start.WorkingDirectory = $Workspace
    $start.Environment['SASH_STATE_DIR'] = $State
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.StandardOutputEncoding = [Text.UTF8Encoding]::new($false, $true)
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        if (-not $process.WaitForExit(30000)) {
            $process.Kill($true)
            throw "Timed out running sash $Arguments"
        }
        $text = $stdout.GetAwaiter().GetResult().Trim()
        if ($process.ExitCode -ne $ExpectedExit) {
            if ($Arguments -contains '--local-paths') {
                throw "Unexpected private preview exit $($process.ExitCode). Check the pair and the TEMP path."
            }
            throw "sash $Arguments exited with $($process.ExitCode). $text"
        }
        return $text
    } finally {
        $process.Dispose()
    }
}

function Test-SashArchive {
    param([string] $Archive, [string] $Scratch, [string] $Version)

    $unpacked = Join-Path $Scratch 'unpacked'
    [IO.Compression.ZipFile]::ExtractToDirectory($Archive, $unpacked)
    foreach ($name in @('README.md', 'README.zh-CN.md')) {
        $guide = [IO.File]::ReadAllText((Join-Path $unpacked $name))
        $review = "https://github.com/Fanglei-Liu/Sash/blob/v$Version/examples/review/$name"
        if (!$guide.Contains($review) -or $guide.Contains('](examples/')) {
            throw "The packaged $name does not link to the versioned host example."
        }
        foreach ($match in [regex]::Matches($guide, 'docs/media/[a-zA-Z0-9.-]+\.(gif|svg|png)')) {
            $asset = Join-Path $unpacked $match.Value
            if (!(Test-Path -LiteralPath $asset -PathType Leaf)) {
                throw "Missing $($match.Value) in the archive."
            }
        }
        if ($guide -match '(href="|\]\()(docs/(?!media/)|evals/|examples/|scripts/)') {
            throw "Unresolved source link in the packaged $name."
        }
    }
    $example = @{
        Executable = Join-Path $unpacked 'sash.exe'
        Workspace = Join-Path $Scratch '示例 workspace'
        State = Join-Path $Scratch 'state'
    }
    [void][IO.Directory]::CreateDirectory($example.Workspace)
    $reported = Invoke-SashExample @example -Arguments @('--version')
    if ($reported -cne "sash $Version") {
        throw "Cargo.toml version $Version disagrees with '$reported'."
    }
    $writer = Join-Path $unpacked 'sash-edit.exe'
    # Check the extracted pair before starting the writer. A same-size
    # substitution in a separate copy must fail without returning paths.
    $preview = @('guide', '--agent', 'writer', '--local-paths', '--ascii-json')
    $local = Invoke-SashExample @example -Arguments $preview | ConvertFrom-Json
    if ($local.guide -cnotlike "*SHA-256*Sash $Version*" -or !$local.guide.Contains($writer)) {
        throw 'The archive needs a paired build. Run package.ps1 without -SkipBuild.'
    }
    foreach ($lang in 'en', 'zh') {
        $options = $preview + @('--lang', $lang)
        $body = Invoke-SashExample @example -Arguments $options | ConvertFrom-Json
        $skill = Invoke-SashExample @example -Arguments ($options + '--skill') | ConvertFrom-Json
        $header = "---`nname: sash-writer`ndescription: "
        if (!$skill.guide.StartsWith($header, [StringComparison]::Ordinal) -or
            !$skill.guide.EndsWith($body.guide, [StringComparison]::Ordinal) -or
            $skill.guide.Split([string[]]@("`n---`n"), [StringSplitOptions]::None).Count -ne 2) {
            throw 'The private skill must contain the complete paired preview.'
        }
    }
    $mixed = Join-Path $Scratch 'mixed pair'
    [void][IO.Directory]::CreateDirectory($mixed)
    $testCli = Join-Path $mixed 'sash.exe'
    Copy-Item -LiteralPath $example.Executable -Destination $testCli
    $bytes = [IO.File]::ReadAllBytes($writer)
    $bytes[-1] = $bytes[-1] -bxor 1
    [IO.File]::WriteAllBytes((Join-Path $mixed 'sash-edit.exe'), $bytes)
    foreach ($argsToTest in $preview, ($preview + '--skill')) {
        $reply = Invoke-SashExample -Executable $testCli -Workspace $example.Workspace -State $example.State -Arguments $argsToTest -ExpectedExit 3
        $rejected = $reply | ConvertFrom-Json
        if ($rejected.error -cne 'local_writer_check_failed' -or $rejected.PSObject.Properties['guide'] -or
            $reply.Contains('mixed pair')) {
            throw 'Preview failed to reject a mismatched writer privately.'
        }
    }
    $reported = Invoke-SashExample -Executable $writer -Workspace $example.Workspace -State $example.State -Arguments @('--version')
    if ($reported -cne "sash-edit $Version") {
        throw "The packaged writer version disagrees with Cargo.toml. Got '$reported'."
    }
    $modules = Join-Path $unpacked 'review'
    & node (Join-Path $PSScriptRoot 'writer-smoke.cjs') $example.Executable $writer $modules
    if ($LASTEXITCODE -ne 0) { throw 'Packaged native writer or review modules failed.' }
    & python -I -B -S -X utf8 (Join-Path $PSScriptRoot 'quoted-edit-smoke.py') $example.Executable $writer
    if ($LASTEXITCODE -ne 0) { throw 'Packaged PowerShell quoted edit checks failed.' }
    $doctor = Invoke-SashExample @example -Arguments @('doctor', '--json') | ConvertFrom-Json
    if (-not $doctor.ok -or $doctor.os -cne 'windows' -or $doctor.arch -cne 'x86_64') {
        throw 'Expected a working Windows x86_64 executable.'
    }
    $markers = @{ cli = '--args-stdin'; mcp = 'sash_verify'; edits = '--exact-replacement --same-index'; writer = 'sash-edit.exe ID --replace'; rename = '--preview-keep-prefix' }
    foreach ($lang in @('en', 'zh')) {
        foreach ($mode in $markers.Keys) {
            $guide = Invoke-SashExample @example -Arguments @('guide', '--agent', $mode, '--lang', $lang)
            $expected = $markers[$mode]
            if (!$guide.Contains($expected) -or (($lang -eq 'zh') -ne ($guide -match '[\u4e00-\u9fff]'))) {
                throw "Wrong packaged project instruction ($mode, $lang)"
            }
        }
    }

    $sample = Join-Path $example.Workspace '设置 file.txt'
    [IO.File]::WriteAllText($sample, 'OLD_FLAG 中文 OLD_FLAG')
    $query = @('find', 'OLD_FLAG', '--scope', 'directory')
    $search = Invoke-SashExample @example -Arguments ($query + '--json') | ConvertFrom-Json
    if (-not $search.id) { throw 'find returned no snapshot ID.' }
    $languages = @{ en = 'matches'; zh = '命中' }
    foreach ($lang in $languages.Keys) {
        $text = Invoke-SashExample @example -Arguments ($query + @('--lang', $lang))
        if ($text -notmatch $languages[$lang]) { throw "Unexpected find output ($lang). $text" }
    }
    [IO.File]::WriteAllText($sample, 'NEW_FLAG 中文 NEW_FLAG')
    $check = @('verify', $search.id, '--expect', 'absent')
    $verified = Invoke-SashExample @example -Arguments ($check + '--json') | ConvertFrom-Json
    if ($verified.verdict -cne 'passed') { throw 'verify did not confirm removal.' }
    $english = Invoke-SashExample @example -Arguments ($check + @('--lang', 'en'))
    $chinese = Invoke-SashExample @example -Arguments ($check + @('--lang', 'zh'))
    if (-not $english -or $chinese -cnotmatch '[\u4e00-\u9fff]' -or $english -ceq $chinese) {
        throw 'Expected distinct English and Chinese verify output.'
    }

    # Confirm the selected bytes, including newlines, even when the new
    # name already exists and an excluded file still contains the old one.
    [IO.File]::WriteAllText((Join-Path $example.Workspace 'excluded.md'), 'OLD_FLAG')
    [IO.File]::WriteAllText($sample, "OLD_FLAG 中文 OLD_FLAG`r`nNEW_FLAG")
    $pair = Invoke-SashExample @example -Arguments (
        $query + @('--also', 'NEW_FLAG', '-g', '*.txt', '--json')
    ) | ConvertFrom-Json
    if (-not $pair.id -or $pair.boundary -cne 'directory' -or
        $pair.files_read -ne 1 -or ($pair.counts -join ',') -cne '2,1') {
        throw 'Unexpected filtered replacement baseline.'
    }
    $exact = @('verify', $pair.id, '--exact-replacement', '--json')
    $ranges = @('read', '--if-unchanged', $pair.id, '--range', '设置 file.txt:2',
                '--range', '设置 file.txt:1', '--ascii-json')
    $read = Invoke-SashExample @example -Arguments $ranges | ConvertFrom-Json
    if (!$read.complete -or $read.baseline_id -cne $pair.id -or $read.items.Count -ne 2 -or
        $read.items[0].text -cne 'NEW_FLAG' -or $read.items[1].text -cne "OLD_FLAG 中文 OLD_FLAG`r`n" -or
        $read.items[0].sha256 -cne $read.items[1].sha256) {
        throw 'Packaged guarded read lost range order or bytes.'
    }
    # The compact report must recover a kept occurrence even when the
    # initial page shows just one hit. The excluded Markdown file stays out.
    [IO.File]::WriteAllText($sample, "OLD_FLAG 中文 OLD_FLAG`r`nOLD_FLAG")
    $protected = Invoke-SashExample @example -Arguments (
        $query + @('--also', 'NEW_FLAG', '-g', '*.txt', '--limit', '1',
                   '--keep-line', '设置 file.txt:1', '--compact')
    ) | ConvertFrom-Json
    [IO.File]::WriteAllText($sample, "OLD_FLAG 中文 OLD_FLAG`r`nNEW_FLAG")
    $kept = Invoke-SashExample @example -Arguments @(
        'verify', $protected.id, '--exact-replacement', '--compact'
    ) | ConvertFrom-Json
    $summary = $kept.edit_summary
    if ($kept.verdict -cne 'passed' -or $summary.changed_path_count -ne 1 -or
        $summary.changed_paths.Count -ne 1 -or $summary.changed_paths_truncated -or
        $summary.changed_paths[0] -cne '设置 file.txt' -or
        $summary.protected_occurrences -ne 2 -or $summary.old_count -ne 2 -or
        $summary.old_locations_truncated -or $summary.old_locations.Count -ne 2 -or
        $summary.old_locations[1].path -cne '设置 file.txt' -or
        $summary.old_locations[1].line -ne 1 -or $summary.old_locations[1].column -ne 13) {
        throw 'Packaged verification lost selected paths or protected occurrences.'
    }
    [IO.File]::WriteAllText($sample, "NEW_FLAG 中文 NEW_FLAG`r`nNEW_FLAG")
    $good = Invoke-SashExample @example -Arguments $exact | ConvertFrom-Json
    $stale = Invoke-SashExample @example -Arguments $ranges -ExpectedExit 2 | ConvertFrom-Json
    if ($stale.complete -or $stale.items.Count -ne 2 -or
        ($stale.items.issue -join ',') -cne 'changed_since_search,changed_since_search' -or
        ($stale.items.text -join '') -cne '') {
        throw 'Packaged guarded read accepted stale ranges.'
    }
    if ($good.cli_exit -ne 0 -or $good.verdict -cne 'passed' -or
        $good.replacement.verified_replacements -ne 2 -or
        $good.edit_summary.changed_path_count -ne 1 -or $good.edit_summary.old_count -ne 0 -or
        $good.edit_summary.changed_paths[0] -cne '设置 file.txt') {
        throw 'Packaged verification did not confirm both substitutions.'
    }
    [IO.File]::WriteAllText($sample, "NEW_FLAG 中文 NEW_FLAG`nNEW_FLAG")
    $bad = Invoke-SashExample @example -Arguments $exact -ExpectedExit 1 | ConvertFrom-Json
    if ($bad.cli_exit -ne 1 -or $bad.verdict -cne 'failed' -or $bad.replacement.mismatch_count -ne 1 -or
        $bad.replacement.mismatches[0].matches_after_eol_conversion -cne 'lf_to_crlf' -or
        $bad.PSObject.Properties['edit_summary']) {
        throw 'Verification missed a line-ending change or reported the wrong native exit.'
    }
    $empty = Invoke-SashExample @example -Arguments (
        $query + @('-g', '*.env', '--json')
    ) -ExpectedExit 2 | ConvertFrom-Json
    if ($empty.cli_exit -ne 2 -or $empty.complete) {
        throw 'A glob selecting no files must report incomplete coverage.'
    }
}

function Assert-SashDestination {
    param([string] $Path, [bool] $Directory)

    if (Test-Path -LiteralPath $Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if ($item.PSIsContainer -ne $Directory -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Refusing to replace or follow $Path"
        }
    }
}

$root = Split-Path -Parent $PSScriptRoot
$tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$scratch = Join-Path $tempRoot ('sash-package-' + [guid]::NewGuid().ToString('N'))
$created = $null
Push-Location -LiteralPath $root
try {
    # Let Cargo parse the manifest and honor its configured target directory.
    $metadata = & cargo metadata --manifest-path Cargo.toml --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
    $manifest = $metadata | ConvertFrom-Json
    $version = ($manifest.packages | Where-Object { $_.name -ceq 'sash-agent' }).version
    $target = $manifest.target_directory
    if ($env:CARGO_BUILD_TARGET) { $target = Join-Path $target $env:CARGO_BUILD_TARGET }
    $binary = Join-Path $target 'release\sash.exe'
    $writer = Join-Path $target 'release\examples\sash-edit.exe'
    if (-not $SkipBuild) {
        & cargo build --release --locked --example sash-edit
        if ($LASTEXITCODE -ne 0) { throw 'Writer build failed.' }
        $size = (Get-Item -LiteralPath $writer).Length
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $writer).Hash.ToLowerInvariant()
        $previous = $env:SASH_PACKAGE_WRITER
        try {
            $env:SASH_PACKAGE_WRITER = "${size}:$hash"
            & cargo build --release --locked --bin sash
            if ($LASTEXITCODE -ne 0) { throw 'CLI build failed.' }
        } finally {
            $env:SASH_PACKAGE_WRITER = $previous
        }
    }
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) { throw "Missing $binary" }
    if (-not (Test-Path -LiteralPath $writer -PathType Leaf)) { throw "Missing $writer" }

    $zipName = "sash-$version-windows-x86_64.zip"
    $dist = Join-Path $root 'dist'
    $outputs = @($zipName, 'DEPENDENCIES.json', 'SHA256SUMS')
    Assert-SashDestination $dist $true
    foreach ($name in $outputs) { Assert-SashDestination (Join-Path $dist $name) $false }

    # A fresh directory for every run. Only publish named outputs after testing.
    $created = New-Item -ItemType Directory -Path $scratch
    $payload = Join-Path $scratch 'payload'
    & python (Join-Path $PSScriptRoot 'notices.py') --output $payload
    if ($LASTEXITCODE -ne 0) { throw 'Dependency notice generation failed.' }
    foreach ($name in @('LICENSE', 'THIRD_PARTY_NOTICES.md', 'Cargo.lock')) {
        Copy-Item -LiteralPath (Join-Path $root $name) -Destination $payload
    }
    # Keep illustrations available offline. Other guides live at the source tag.
    $media = Join-Path $payload 'docs/media'
    [void][IO.Directory]::CreateDirectory($media)
    foreach ($asset in @(
        'sash-light.svg', 'sash-dark.svg',
        'benchmark.gif', 'benchmark.zh-CN.gif',
        'savings.png', 'savings.zh-CN.png',
        'rename.gif', 'rename.zh-CN.gif'
    )) {
        Copy-Item -LiteralPath (Join-Path $root "docs/media/$asset") -Destination $media
    }
    foreach ($name in @('README.md', 'README.zh-CN.md')) {
        $document = [IO.File]::ReadAllText((Join-Path $root $name))
        $sourceUrl = "https://github.com/Fanglei-Liu/Sash/blob/v$version/"
        $document = $document -creplace '(?<=\]\(|href=")(?=docs/(?!media/)|evals/|examples/|scripts/|CONTRIBUTING\.md|SECURITY\.md|CHANGELOG\.md)', $sourceUrl
        [IO.File]::WriteAllText((Join-Path $payload $name), $document, [Text.UTF8Encoding]::new($false))
    }
    Copy-Item -LiteralPath $binary -Destination $payload
    Copy-Item -LiteralPath $writer -Destination $payload
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'sash-edit.py') -Destination $payload
    # Only ship the host's built-in-only runtime modules. No test fixtures,
    # project configuration, dependencies or default approval callback.
    $modules = [IO.Directory]::CreateDirectory((Join-Path $payload 'review')).FullName
    foreach ($name in @('session.cjs', 'prepare.cjs', 'review.cjs', 'paths.cjs', 'pairs.cjs')) {
        Copy-Item -LiteralPath (Join-Path $root "examples/review/$name") -Destination $modules
    }
    $archive = Join-Path $scratch $zipName
    [IO.Compression.ZipFile]::CreateFromDirectory($payload, $archive)
    Test-SashArchive $archive $scratch $version
    & python -I -B (Join-Path $PSScriptRoot 'plan-demo.py') (Join-Path $scratch 'unpacked/sash.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged mixed-encoding plan or verification failed.' }
    & python -I -B (Join-Path $PSScriptRoot 'edit-smoke.py') (Join-Path $scratch 'unpacked/sash.exe') (Join-Path $scratch 'unpacked/sash-edit.py')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged host edit checks failed.' }
    & python -B (Join-Path $PSScriptRoot 'doctor-handoff.py') (Join-Path $scratch 'unpacked/sash.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged shell handoff check failed.' }
    & python -X utf8 -B (Join-Path $root 'evals/json_handoff.py') (Join-Path $scratch 'unpacked/sash.exe') --ascii-json
    if ($LASTEXITCODE -ne 0) { throw 'Packaged JSON handoff check failed.' }
    & python -B (Join-Path $root 'evals/byte_handoff.py') (Join-Path $scratch 'unpacked/sash.exe') (Join-Path $scratch 'bytes.json')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged binary handoff check failed.' }
    & python -B (Join-Path $root 'evals/git_line_endings.py') (Join-Path $scratch 'unpacked/sash.exe') (Join-Path $scratch 'git-eol.json')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged Git line ending check failed.' }
    if ($CheckLinks) {
        & python -I -B (Join-Path $root 'evals/trials/link_checks.py') (Join-Path $scratch 'unpacked/sash.exe')
        if ($LASTEXITCODE -ne 0) { throw 'Packaged filesystem link checks failed.' }
    }
    & {
        $PSNativeCommandArgumentPassing = 'Legacy'
        & (Join-Path $PSScriptRoot 'shell-smoke.ps1') -Sash (Join-Path $scratch 'unpacked/sash.exe')
    }
    & python (Join-Path $PSScriptRoot 'changes-smoke.py') (Join-Path $scratch 'unpacked/sash.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged Git scope smoke test failed.' }
    & python -B (Join-Path $root 'evals/compact_replies.py') (Join-Path $scratch 'unpacked/sash.exe') |
        Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Packaged compact replies or saved page recovery failed.' }
    & python (Join-Path $PSScriptRoot 'mcp-smoke.py') (Join-Path $scratch 'unpacked/sash.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged MCP smoke test failed.' }
    & python (Join-Path $PSScriptRoot 'run-smoke.py') (Join-Path $scratch 'unpacked/sash.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged native process smoke test failed.' }
    & python (Join-Path $PSScriptRoot 'tail-smoke.py') (Join-Path $scratch 'unpacked/sash.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Packaged long log smoke test failed.' }
    $diagnosisArgs = @()
    if (-not $CheckRust) { $diagnosisArgs += '--excerpts-only' }
    & python -I -B (Join-Path $PSScriptRoot 'test-diagnosis.py') (Join-Path $scratch 'unpacked/sash.exe') @diagnosisArgs
    if ($LASTEXITCODE -ne 0) { throw 'Packaged failure diagnosis checks failed.' }
    & python -B (Join-Path $root 'evals/output_pages.py') (Join-Path $scratch 'unpacked/sash.exe') --check
    if ($LASTEXITCODE -ne 0) { throw 'Packaged saved log navigation failed.' }

    Copy-Item -LiteralPath (Join-Path $payload 'DEPENDENCIES.json') -Destination $scratch
    $lines = foreach ($name in @($zipName, 'DEPENDENCIES.json')) {
        $hash = Get-FileHash -LiteralPath (Join-Path $scratch $name) -Algorithm SHA256
        $hash.Hash.ToLowerInvariant() + '  ' + $name
    }
    [IO.File]::WriteAllText((Join-Path $scratch 'SHA256SUMS'), ($lines -join [char]10) + [char]10)
    [void][IO.Directory]::CreateDirectory($dist)
    foreach ($name in $outputs) {
        [IO.File]::Move((Join-Path $scratch $name), (Join-Path $dist $name), $true)
    }
    Write-Host "Verified and published dist/$zipName, dist/DEPENDENCIES.json and dist/SHA256SUMS"
} finally {
    Pop-Location
    if ($created) {
        $actual = Get-Item -LiteralPath $created.FullName -Force
        if ($actual.FullName -ne $scratch -or
            $actual.Parent.FullName -ne [IO.Path]::TrimEndingDirectorySeparator($tempRoot) -or
            ($actual.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Refusing to remove unexpected path $($actual.FullName)"
        }
        Remove-Item -LiteralPath $actual.FullName -Recurse -Force
    }
}
