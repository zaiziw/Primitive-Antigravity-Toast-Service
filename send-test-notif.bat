@echo off
setlocal
set "AGY_BAT_SELF=%~f0"
set "AGY_BAT_MODE=%~1"
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$raw = [System.IO.File]::ReadAllText($env:AGY_BAT_SELF, [System.Text.Encoding]::UTF8); $m = '# === ' + 'PS_START ==='; $idx = $raw.IndexOf($m); if ($idx -lt 0) { Write-Error 'Missing PS marker'; exit 1 }; $code = $raw.Substring($idx + $m.Length); & ([scriptblock]::Create($code)) $env:AGY_BAT_MODE"
exit /b %ERRORLEVEL%
# === PS_START ===
param([string]$Mode = '')

[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
[Console]::InputEncoding = [System.Text.Encoding]::UTF8

[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null

$script:LastPickedFinishedId = ''
$script:LastPickedApprovalId = ''
$script:LastPickedQuestionId = ''

$MockApprovals = @(
    'cargo test --manifest-path D:\antigravity\agy-notif-bar\Cargo.toml',
    'Stop-Process -Name agy-notif-bar -Force; cargo build --release',
    'Get-ChildItem -Path docs -Filter *.html | Select-Object Name'
)

$MockQuestions = @(
    '工作区还有未提交的文档改动，希望合并提交还是拆分为独立 commit？',
    '是否同时更新在线演示页与测试通知脚本？',
    '请选择默认的贴边位置与拖曳样式偏好？'
)

$MockFinished = @(
    'Agent finished: 四向贴边 AK/UI 原生落地验收',
    'Agent finished: Direct2D 分层窗口性能优化',
    'Agent finished: 多屏 DPI 自适应与热插拔检查'
)

function Get-AgyRoots {
    $homeDir = $env:USERPROFILE
    if ([string]::IsNullOrWhiteSpace($homeDir)) { return @() }
    $roots = @(
        (Join-Path $homeDir '.gemini\antigravity'),
        (Join-Path $homeDir '.gemini\antigravity-ide')
    )
    return @($roots | Where-Object { Test-Path -LiteralPath $_ -PathType Container })
}

function Decode-PbtxtQuotedString([string]$raw) {
    $bytes = New-Object System.Collections.Generic.List[byte]
    $utf8 = [System.Text.Encoding]::UTF8
    $i = 0
    $len = $raw.Length
    while ($i -lt $len) {
        $ch = $raw[$i]
        if ($ch -eq '\' -and ($i + 1) -lt $len) {
            $i++
            $next = $raw[$i]
            switch ($next) {
                '"'  { $bytes.Add([byte][char]'"'); $i++ }
                '\'  { $bytes.Add([byte][char]'\'); $i++ }
                'n'  { $bytes.Add(10); $i++ }
                'r'  { $bytes.Add(13); $i++ }
                't'  { $bytes.Add(9); $i++ }
                "'"  { $bytes.Add([byte][char]"'"); $i++ }
                default {
                    if ($next -ge '0' -and $next -le '7') {
                        $val = [int]([char]$next) - [int]([char]'0')
                        $i++
                        for ($k = 0; $k -lt 2; $k++) {
                            if ($i -lt $len -and $raw[$i] -ge '0' -and $raw[$i] -le '7') {
                                $val = ($val * 8 + ([int]([char]$raw[$i]) - [int]([char]'0'))) -band 0xFF
                                $i++
                            } else {
                                break
                            }
                        }
                        $bytes.Add([byte]$val)
                    } else {
                        foreach ($b in $utf8.GetBytes([string]$next)) { $bytes.Add($b) }
                        $i++
                    }
                }
            }
        } else {
            foreach ($b in $utf8.GetBytes([string]$ch)) { $bytes.Add($b) }
            $i++
        }
    }
    return $utf8.GetString($bytes.ToArray())
}

function Read-AnnotationMeta([string]$pbtxtPath) {
    if (-not (Test-Path -LiteralPath $pbtxtPath -PathType Leaf)) { return $null }
    try {
        $text = [System.IO.File]::ReadAllText($pbtxtPath, [System.Text.Encoding]::UTF8)
    } catch {
        return $null
    }
    $title = $null
    $mTitle = [regex]::Match($text, '(?<![A-Za-z0-9_])title\s*:\s*"((?:\\.|[^"\\])*)"')
    if ($mTitle.Success) {
        $decoded = (Decode-PbtxtQuotedString $mTitle.Groups[1].Value).Trim()
        if (-not [string]::IsNullOrWhiteSpace($decoded)) {
            $title = $decoded
        }
    }
    $archived = $false
    if ([regex]::IsMatch($text, '(?<![A-Za-z0-9_])archived\s*:\s*true(?![A-Za-z0-9_])')) {
        $archived = $true
    }
    $lastViewSecs = [int64]0
    $mView = [regex]::Match($text, '(?<![A-Za-z0-9_])last_user_view_time\s*:\s*\{([^}]*)\}')
    if ($mView.Success) {
        $mSecs = [regex]::Match($mView.Groups[1].Value, '(?<![A-Za-z0-9_])seconds\s*:\s*(\d+)')
        if ($mSecs.Success) {
            $lastViewSecs = [int64]$mSecs.Groups[1].Value
        }
    }
    return [pscustomobject]@{
        Title            = $title
        Archived         = $archived
        LastUserViewSecs = $lastViewSecs
    }
}

function Get-RecentDbIds([string]$convDir, [int]$limit) {
    $best = @{}
    if (-not (Test-Path -LiteralPath $convDir -PathType Container)) { return @() }
    Get-ChildItem -LiteralPath $convDir -File -ErrorAction SilentlyContinue | ForEach-Object {
        $name = $_.Name
        $id = $null
        if ($name.EndsWith('.db')) {
            $id = $name.Substring(0, $name.Length - 3)
        } elseif ($name.EndsWith('.db-wal')) {
            $id = $name.Substring(0, $name.Length - 7)
        } elseif ($name.EndsWith('.db-shm')) {
            $id = $name.Substring(0, $name.Length - 7)
        }
        if ($id) {
            $mt = ([DateTimeOffset]$_.LastWriteTimeUtc).ToUnixTimeSeconds()
            if (-not $best.ContainsKey($id) -or $mt -gt $best[$id]) {
                $best[$id] = $mt
            }
        }
    }
    $rows = foreach ($k in $best.Keys) {
        [pscustomobject]@{ Id = $k; Mtime = [int64]$best[$k] }
    }
    return @($rows | Sort-Object -Property Mtime -Descending | Select-Object -First $limit)
}

function Get-RecentAnnotationIds([string]$annDir, [int]$limit) {
    if (-not (Test-Path -LiteralPath $annDir -PathType Container)) { return @() }
    $rows = Get-ChildItem -LiteralPath $annDir -Filter '*.pbtxt' -File -ErrorAction SilentlyContinue | ForEach-Object {
        $id = $_.BaseName
        $mt = ([DateTimeOffset]$_.LastWriteTimeUtc).ToUnixTimeSeconds()
        [pscustomobject]@{ Id = $id; Mtime = [int64]$mt }
    }
    return @($rows | Sort-Object -Property Mtime -Descending | Select-Object -First $limit)
}

function Get-RecentRealFinishedCandidates {
    $roots = Get-AgyRoots
    $seen = @{}
    $active = New-Object System.Collections.Generic.List[object]
    $archived = New-Object System.Collections.Generic.List[object]
    foreach ($root in $roots) {
        $convDir = Join-Path $root 'conversations'
        $annDir = Join-Path $root 'annotations'
        $entries = @()
        $entries += Get-RecentDbIds -convDir $convDir -limit 32
        $entries += Get-RecentAnnotationIds -annDir $annDir -limit 32
        foreach ($e in ($entries | Sort-Object -Property Mtime -Descending)) {
            if ($seen.ContainsKey($e.Id)) { continue }
            $seen[$e.Id] = $true
            $meta = Read-AnnotationMeta (Join-Path $annDir "$($e.Id).pbtxt")
            if ($null -eq $meta -or [string]::IsNullOrWhiteSpace($meta.Title)) { continue }
            $obj = [pscustomobject]@{
                Id    = $e.Id
                Title = $meta.Title
                Mtime = $e.Mtime
            }
            if ($meta.Archived) {
                $archived.Add($obj)
            } else {
                $active.Add($obj)
            }
        }
    }
    if ($active.Count -gt 0) {
        return @($active.ToArray() | Sort-Object -Property Mtime -Descending)
    }
    return @($archived.ToArray() | Sort-Object -Property Mtime -Descending)
}

function Pick-RealFinishedCandidate {
    $list = Get-RecentRealFinishedCandidates
    if ($list.Count -eq 0) { return $null }
    if ($list.Count -eq 1) {
        $script:LastPickedFinishedId = $list[0].Id
        return $list[0]
    }
    # Skip index 0 (most recently active/viewed) so clicking visibly switches conversations.
    $pool = @($list | Select-Object -Skip 1)
    if ($script:LastPickedFinishedId) {
        $rotated = @($pool | Where-Object { $_.Id -ne $script:LastPickedFinishedId })
        if ($rotated.Count -gt 0) { $pool = $rotated }
    }
    $picked = $pool | Get-Random
    $script:LastPickedFinishedId = $picked.Id
    return $picked
}

function Collapse-Ws([string]$s) {
    if ($null -eq $s) { return '' }
    return ([regex]::Replace($s, '\s+', ' ')).Trim()
}

function Unwrap-JsonString([string]$raw) {
    $t = $raw.Trim()
    if ($t.Length -ge 2 -and $t.StartsWith('"') -and $t.EndsWith('"')) {
        try {
            $u = $t | ConvertFrom-Json -ErrorAction Stop
            if ($u -is [string]) { return $u }
        } catch {
            # fall through
        }
    }
    return $raw
}

function Read-TailUtf8([string]$path, [int]$maxBytes = 65536) {
    try {
        $fs = [System.IO.File]::Open($path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        try {
            $len = $fs.Length
            $dropped = $false
            if ($len -gt $maxBytes) {
                $null = $fs.Seek($len - $maxBytes, [System.IO.SeekOrigin]::Begin)
                $dropped = $true
            }
            $toRead = [int]($len - $fs.Position)
            if ($toRead -le 0) { return '' }
            $buf = New-Object byte[] $toRead
            $read = 0
            while ($read -lt $toRead) {
                $n = $fs.Read($buf, $read, $toRead - $read)
                if ($n -le 0) { break }
                $read += $n
            }
            $start = 0
            if ($dropped) {
                for ($i = 0; $i -lt $read; $i++) {
                    if ($buf[$i] -eq 10) {
                        $start = $i + 1
                        break
                    }
                }
            }
            return [System.Text.Encoding]::UTF8.GetString($buf, $start, $read - $start)
        } finally {
            $fs.Dispose()
        }
    } catch {
        return ''
    }
}

function Extract-ToolCallArgs([string]$tailText) {
    $preferred = New-Object System.Collections.Generic.List[string]
    $others = New-Object System.Collections.Generic.List[string]
    $allNorm = New-Object System.Collections.Generic.List[string]
    $lines = $tailText -split "`r?`n"
    for ($i = $lines.Length - 1; $i -ge 0; $i--) {
        $line = $lines[$i].Trim()
        if ([string]::IsNullOrEmpty($line)) { continue }
        try {
            $obj = $line | ConvertFrom-Json -ErrorAction Stop
        } catch {
            continue
        }
        if ($null -eq $obj.tool_calls) { continue }
        foreach ($tc in @($obj.tool_calls)) {
            if ($null -eq $tc.args) { continue }
            foreach ($prop in $tc.args.PSObject.Properties) {
                if ($prop.Value -isnot [string]) { continue }
                $unwrapped = Unwrap-JsonString $prop.Value
                $norm = Collapse-Ws $unwrapped
                if ([string]::IsNullOrEmpty($norm)) { continue }
                $allNorm.Add($norm.ToLowerInvariant())
                if ($norm.Length -ge 8 -and $norm.Length -le 120) {
                    if ($prop.Name -eq 'CommandLine') {
                        $preferred.Add($norm)
                    } else {
                        $others.Add($norm)
                    }
                }
            }
        }
    }
    return [pscustomobject]@{
        Preferred = @($preferred)
        Others    = @($others)
        AllLower  = @($allNorm)
    }
}

function Pick-RealApprovalCandidate {
    $roots = Get-AgyRoots
    $cands = New-Object System.Collections.Generic.List[object]
    foreach ($root in $roots) {
        $convDir = Join-Path $root 'conversations'
        $brainDir = Join-Path $root 'brain'
        if (Test-Path -LiteralPath $convDir -PathType Container) {
            foreach ($e in (Get-RecentDbIds -convDir $convDir -limit 16)) {
                $txPath = Join-Path $brainDir "$($e.Id)\.system_generated\logs\transcript.jsonl"
                if (-not (Test-Path -LiteralPath $txPath -PathType Leaf)) { continue }
                $txItem = Get-Item -LiteralPath $txPath -ErrorAction SilentlyContinue
                $txMt = if ($txItem) { ([DateTimeOffset]$txItem.LastWriteTimeUtc).ToUnixTimeSeconds() } else { 0 }
                $bestMt = if ($txMt -gt $e.Mtime) { $txMt } else { $e.Mtime }
                $cands.Add([pscustomobject]@{ Id = $e.Id; Mtime = [int64]$bestMt; Root = $root; TxPath = $txPath })
            }
        } elseif (Test-Path -LiteralPath $brainDir -PathType Container) {
            Get-ChildItem -LiteralPath $brainDir -Directory -ErrorAction SilentlyContinue | ForEach-Object {
                $txPath = Join-Path $_.FullName '.system_generated\logs\transcript.jsonl'
                if (-not (Test-Path -LiteralPath $txPath -PathType Leaf)) { continue }
                $txItem = Get-Item -LiteralPath $txPath -ErrorAction SilentlyContinue
                $txMt = if ($txItem) { ([DateTimeOffset]$txItem.LastWriteTimeUtc).ToUnixTimeSeconds() } else { 0 }
                $cands.Add([pscustomobject]@{ Id = $_.Name; Mtime = [int64]$txMt; Root = $root; TxPath = $txPath })
            }
        }
    }
    if ($cands.Count -eq 0) { return $null }
    $top = @($cands | Sort-Object -Property Mtime -Descending | Select-Object -First 8)

    $parsed = New-Object System.Collections.Generic.List[object]
    foreach ($c in $top) {
        $tail = Read-TailUtf8 -path $c.TxPath -maxBytes 65536
        $ext = Extract-ToolCallArgs $tail
        $meta = Read-AnnotationMeta (Join-Path $c.Root "annotations\$($c.Id).pbtxt")
        $dispTitle = if ($meta -and $meta.Title) { $meta.Title } else { '<无标题>' }
        $parsed.Add([pscustomobject]@{
            Id        = $c.Id
            Title     = $dispTitle
            Mtime     = $c.Mtime
            Preferred = $ext.Preferred
            Others    = $ext.Others
            AllLower  = $ext.AllLower
        })
    }

    # Find commands that do NOT appear in any higher-ranked candidate's tail (so transcript.rs resolves exact target).
    $uniqueHits = New-Object System.Collections.Generic.List[object]
    $fallbackHits = New-Object System.Collections.Generic.List[object]
    for ($i = 0; $i -lt $parsed.Count; $i++) {
        $cur = $parsed[$i]
        $choices = @($cur.Preferred) + @($cur.Others)
        if ($choices.Count -eq 0) { continue }
        $foundUnique = $null
        foreach ($cmd in $choices) {
            $needleFull = $cmd.ToLowerInvariant()
            $needlePrefix = if ($needleFull.Length -gt 48) { $needleFull.Substring(0, 48) } else { $needleFull }
            $collides = $false
            for ($j = 0; $j -lt $i; $j++) {
                foreach ($other in $parsed[$j].AllLower) {
                    if ($other.Contains($needleFull) -or ($needlePrefix.Length -ge 4 -and $other.Contains($needlePrefix)) -or ($other.Length -ge 6 -and $needleFull.Contains($other))) {
                        $collides = $true
                        break
                    }
                }
                if ($collides) { break }
            }
            if (-not $collides) {
                $foundUnique = $cmd
                break
            }
        }
        if ($null -ne $foundUnique) {
            $uniqueHits.Add([pscustomobject]@{ Id = $cur.Id; Title = $cur.Title; Command = $foundUnique; Index = $i })
        } else {
            $fallbackHits.Add([pscustomobject]@{ Id = $cur.Id; Title = $cur.Title; Command = $choices[0]; Index = $i })
        }
    }

    $pool = if ($uniqueHits.Count -gt 0) { $uniqueHits.ToArray() } else { $fallbackHits.ToArray() }
    if ($pool.Count -eq 0) { return $null }

    # Prefer a non-zero index (not currently open top tab) and rotate away from last picked.
    $nonTop = @($pool | Where-Object { $_.Index -gt 0 })
    if ($nonTop.Count -gt 0) { $pool = $nonTop }
    if ($script:LastPickedApprovalId) {
        $rotated = @($pool | Where-Object { $_.Id -ne $script:LastPickedApprovalId })
        if ($rotated.Count -gt 0) { $pool = $rotated }
    }
    $picked = $pool | Get-Random
    $script:LastPickedApprovalId = $picked.Id
    return $picked
}

function Pick-RealQuestionCandidate {
    $roots = Get-AgyRoots
    $cands = New-Object System.Collections.Generic.List[object]
    foreach ($root in $roots) {
        $convDir = Join-Path $root 'conversations'
        $brainDir = Join-Path $root 'brain'
        if (Test-Path -LiteralPath $convDir -PathType Container) {
            foreach ($e in (Get-RecentDbIds -convDir $convDir -limit 16)) {
                $txPath = Join-Path $brainDir "$($e.Id)\.system_generated\logs\transcript.jsonl"
                if (-not (Test-Path -LiteralPath $txPath -PathType Leaf)) { continue }
                $txItem = Get-Item -LiteralPath $txPath -ErrorAction SilentlyContinue
                $txMt = if ($txItem) { ([DateTimeOffset]$txItem.LastWriteTimeUtc).ToUnixTimeSeconds() } else { 0 }
                $bestMt = if ($txMt -gt $e.Mtime) { $txMt } else { $e.Mtime }
                $cands.Add([pscustomobject]@{ Id = $e.Id; Mtime = [int64]$bestMt; Root = $root; TxPath = $txPath })
            }
        }
    }
    if ($cands.Count -eq 0) { return $null }
    $top = @($cands | Sort-Object -Property Mtime -Descending | Select-Object -First 8)
    $hits = New-Object System.Collections.Generic.List[object]
    foreach ($c in $top) {
        $tail = Read-TailUtf8 -path $c.TxPath -maxBytes 65536
        if ([string]::IsNullOrEmpty($tail)) { continue }
        $lines = $tail -split "`r?`n"
        $foundQ = $null
        for ($i = $lines.Length - 1; $i -ge 0; $i--) {
            $line = $lines[$i].Trim()
            if (-not $line.Contains('ask_question')) { continue }
            try {
                $obj = $line | ConvertFrom-Json -ErrorAction Stop
            } catch { continue }
            if ($null -eq $obj.tool_calls) { continue }
            foreach ($tc in @($obj.tool_calls)) {
                if ($tc.name -ne 'ask_question' -or $null -eq $tc.args -or $null -eq $tc.args.questions) { continue }
                $qRaw = [string]$tc.args.questions
                try {
                    $qArr = $qRaw | ConvertFrom-Json -ErrorAction Stop
                    if ($qArr -and $qArr.Count -gt 0 -and $qArr[0].question) {
                        $foundQ = Collapse-Ws ([string]$qArr[0].question)
                        break
                    }
                } catch { continue }
            }
            if ($foundQ) { break }
        }
        if ($foundQ) {
            $meta = Read-AnnotationMeta (Join-Path $c.Root "annotations\$($c.Id).pbtxt")
            $dispTitle = if ($meta -and $meta.Title) { $meta.Title } else { '<无标题>' }
            $hits.Add([pscustomobject]@{ Id = $c.Id; Title = $dispTitle; Question = $foundQ })
        }
    }
    if ($hits.Count -eq 0) { return $null }
    $pool = $hits.ToArray()
    if ($script:LastPickedQuestionId) {
        $rotated = @($pool | Where-Object { $_.Id -ne $script:LastPickedQuestionId })
        if ($rotated.Count -gt 0) { $pool = $rotated }
    }
    $picked = $pool | Get-Random
    $script:LastPickedQuestionId = $picked.Id
    return $picked
}

function Send-AgyToast {
    param(
        [string]$Title,
        [string]$Body,
        [string]$Prefix,
        [string]$MetaNote = '',
        [switch]$DryRun
    )
    $t1 = [System.Security.SecurityElement]::Escape($Title)
    $t2 = [System.Security.SecurityElement]::Escape($Body)
    $xml = "<toast><visual><binding template='ToastGeneric'><text>$t1</text><text>$t2</text></binding></visual><audio silent='true'/></toast>"
    $doc = New-Object Windows.Data.Xml.Dom.XmlDocument
    $doc.LoadXml($xml)
    $ts = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $rnd = Get-Random -Minimum 10000 -Maximum 99999
    $tag = "$Prefix-$rnd-$ts"
    $suffix = if ($MetaNote) { " | $MetaNote" } else { '' }

    if ($DryRun) {
        Write-Host "[DRYRUN OK] $tag | $Title | $Body$suffix" -ForegroundColor Cyan
        return $true
    }

    try {
        $n = New-Object Windows.UI.Notifications.ToastNotification $doc
        $n.Tag = $tag
        $mgr = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('electron.app.Antigravity')
        $mgr.Show($n)
        Write-Host "[已发送] $tag | $Body$suffix" -ForegroundColor Green
        return $true
    } catch {
        Write-Host "[发送失败] $($_.Exception.Message)" -ForegroundColor Red
        return $false
    }
}

function Send-MockApproval([switch]$DryRun) {
    $body = $MockApprovals | Get-Random
    return (Send-AgyToast -Title '请求您授权：' -Body $body -Prefix 'sim-appr' -MetaNote '模拟假数据' -DryRun:$DryRun)
}

function Send-MockQuestion([switch]$DryRun) {
    $body = $MockQuestions | Get-Random
    return (Send-AgyToast -Title '智能体有多个问题需要您回答：' -Body $body -Prefix 'sim-q' -MetaNote '模拟假数据' -DryRun:$DryRun)
}

function Send-MockFinished([switch]$DryRun) {
    $body = $MockFinished | Get-Random
    return (Send-AgyToast -Title 'Antigravity' -Body $body -Prefix 'sim-fin' -MetaNote '模拟假数据' -DryRun:$DryRun)
}

function Send-RealQuestion([switch]$DryRun) {
    $cand = Pick-RealQuestionCandidate
    if ($null -eq $cand) {
        Write-Host '[回退模拟] 未在近期 transcript.jsonl 中找到可用提问记录，改发模拟通知' -ForegroundColor DarkYellow
        return (Send-MockQuestion -DryRun:$DryRun)
    }
    $shortId = if ($cand.Id.Length -gt 8) { $cand.Id.Substring(0, 8) } else { $cand.Id }
    return (Send-AgyToast -Title '智能体有多个问题需要您回答：' -Body $cand.Question -Prefix 'sim-real-q' -MetaNote "目标id=$shortId ($($cand.Title))" -DryRun:$DryRun)
}

function Send-RealFinished([switch]$DryRun) {
    $cand = Pick-RealFinishedCandidate
    if ($null -eq $cand) {
        Write-Host '[回退模拟] 未找到本地真实会话 annotation，改发模拟通知' -ForegroundColor DarkYellow
        return (Send-MockFinished -DryRun:$DryRun)
    }
    $shortId = if ($cand.Id.Length -gt 8) { $cand.Id.Substring(0, 8) } else { $cand.Id }
    return (Send-AgyToast -Title 'Antigravity' -Body "Agent finished: $($cand.Title)" -Prefix 'sim-real-fin' -MetaNote "目标id=$shortId" -DryRun:$DryRun)
}

function Send-RealApproval([switch]$DryRun) {
    $cand = Pick-RealApprovalCandidate
    if ($null -eq $cand) {
        Write-Host '[回退模拟] 未在近期 transcript.jsonl 中找到可用命令，改发模拟通知' -ForegroundColor DarkYellow
        return (Send-MockApproval -DryRun:$DryRun)
    }
    $shortId = if ($cand.Id.Length -gt 8) { $cand.Id.Substring(0, 8) } else { $cand.Id }
    return (Send-AgyToast -Title '请求您授权：' -Body $cand.Command -Prefix 'sim-real-appr' -MetaNote "目标id=$shortId ($($cand.Title))" -DryRun:$DryRun)
}

function Send-RealBatch {
    $ok = $true
    $ok = (Send-RealFinished) -and $ok
    Start-Sleep -Milliseconds 700
    $ok = (Send-RealQuestion) -and $ok
    Start-Sleep -Milliseconds 700
    $ok = (Send-RealApproval) -and $ok
    return $ok
}

switch ($Mode.ToLowerInvariant()) {
    'finished'      { if (Send-RealFinished) { exit 0 } else { exit 1 } }
    'real-finished' { if (Send-RealFinished) { exit 0 } else { exit 1 } }
    'approval'      { if (Send-RealApproval) { exit 0 } else { exit 1 } }
    'real-approval' { if (Send-RealApproval) { exit 0 } else { exit 1 } }
    'question'      { if (Send-RealQuestion) { exit 0 } else { exit 1 } }
    'real-question' { if (Send-RealQuestion) { exit 0 } else { exit 1 } }
    'batch'         { if (Send-RealBatch)    { exit 0 } else { exit 1 } }
    'real-batch'    { if (Send-RealBatch)    { exit 0 } else { exit 1 } }
    'mock-approval' { if (Send-MockApproval) { exit 0 } else { exit 1 } }
    'mock-question' { if (Send-MockQuestion) { exit 0 } else { exit 1 } }
    'mock-finished' { if (Send-MockFinished) { exit 0 } else { exit 1 } }
    'dryrun' {
        [void](Send-RealFinished -DryRun)
        [void](Send-RealApproval -DryRun)
        [void](Send-RealQuestion -DryRun)
        exit 0
    }
}

while ($true) {
    Write-Host ''
    Write-Host '================================================' -ForegroundColor Yellow
    Write-Host '  agy-notif-bar 测试通知发送工具（真实跳转版）' -ForegroundColor White
    Write-Host '================================================' -ForegroundColor Yellow
    Write-Host '  [1] 发送 1 条 真实已完成（自动选会话，测跳转）'
    Write-Host '  [2] 发送 1 条 真实待审批（自动抽命令，测反查+跳转）'
    Write-Host '  [3] 连发 3 条 真实混合（1 完成 + 1 提问 + 1 待审批）'
    Write-Host '  [4] 发送 1 条 模拟待审批（假数据，仅测 UI/动效）'
    Write-Host '  [5] 发送 1 条 模拟已完成（假数据，仅测 UI/动效）'
    Write-Host '  [6] 发送 1 条 真实提问（自动抽 ask_question，测反查+跳转）'
    Write-Host '  [7] 发送 1 条 模拟提问（假数据，仅测 UI/动效）'
    Write-Host '  [0] 退出'
    Write-Host ''
    $choice = Read-Host '请选择 [1/2/3/4/5/6/7/0]'
    switch ($choice.Trim()) {
        '1' { [void](Send-RealFinished) }
        '2' { [void](Send-RealApproval) }
        '3' { [void](Send-RealBatch) }
        '4' { [void](Send-MockApproval) }
        '5' { [void](Send-MockFinished) }
        '6' { [void](Send-RealQuestion) }
        '7' { [void](Send-MockQuestion) }
        '0' { exit 0 }
        default { Write-Host '无效选项，请输入 1 / 2 / 3 / 4 / 5 / 6 / 7 / 0' -ForegroundColor DarkYellow }
    }
}
