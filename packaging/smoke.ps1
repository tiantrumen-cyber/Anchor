# Run in a dedicated process: powershell -NoProfile -File packaging/smoke.ps1 [-ExerciseFocus]
param([string] $Binary, [switch] $ExerciseFocus, [switch] $Replay, [switch] $LongAdvice)
$ErrorActionPreference = 'Stop'
if (!$Binary) { $Binary = Join-Path $PSScriptRoot '..\target\release\Anchor.exe' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ("Anchor-smoke-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory $work | Out-Null
Write-Output "QA artifacts: $work"
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Runtime.InteropServices;
public class AnchorQA {
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rectangle rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    public static Rectangle Prompt(Bitmap b) {
        int left=b.Width,top=b.Height,right=0,bottom=0;
        // The add button is below the hero. Restrict the search to avoid its gradient.
        for (int y=b.Height/4; y<b.Height*3/4; ++y) { int run=0;
        for (int x=b.Width/2; x<b.Width; ++x) {
            Color c=b.GetPixel(x,y);
            if (Math.Abs(c.R-2)>4 || Math.Abs(c.G-119)>4 || Math.Abs(c.B-181)>4) {run=0; continue;} if (++run < 45) continue;
            left=Math.Min(left,x-run+1);top=Math.Min(top,y);right=Math.Max(right,x);bottom=Math.Max(bottom,y);
        }
        } return Rectangle.FromLTRB(left,top,right+1,bottom+1);
    }
    public static Rectangle Discard(Bitmap b) {
        int left=b.Width,top=b.Height,right=-1,bottom=-1;
        for (int y=b.Height/4; y<b.Height*3/4; ++y) {
            for (int x=b.Width/4; x<b.Width*3/4; ++x) {
                Color c=b.GetPixel(x,y);
                if (Math.Abs(c.R-170)>4 || Math.Abs(c.G-49)>4 || Math.Abs(c.B-56)>4) continue;
                left=Math.Min(left,x); top=Math.Min(top,y); right=Math.Max(right,x); bottom=Math.Max(bottom,y);
            }
        }
        return right<left ? Rectangle.Empty : Rectangle.FromLTRB(left,top,right+1,bottom+1);
    }
}
"@
function Save-ClientImage([IntPtr]$Handle, [string]$Name) {
    if ($Replay) {
        [IO.File]::WriteAllText("$work\capture-frame","1")
        for ($n=0;$n -lt 80 -and (Test-Path "$work\capture-frame");$n++){Start-Sleep -Milliseconds 80}
        if(Test-Path "$work\capture-frame"){throw "No rendered frame for $Name"}
        Copy-Item -LiteralPath "$work\frame.png" -Destination "$work\$Name.png"
        $native=[Drawing.Bitmap]::FromFile("$work\$Name.png")
        try {
            # Anchor's update() fits the 1240 x 848 logical canvas to the viewport.
            # Replay PointerMoved / PointerButton take egui logical points, not pixels.
            $script:factor=[Math]::Min($native.Width/1240.0,$native.Height/848.0)
            $script:factor=[Math]::Max(0.65,[Math]::Min(1.4,$script:factor))
            return [AnchorQA]::Prompt($native)
        }finally{$native.Dispose()}
    }
    $r = New-Object Drawing.Rectangle
    if (![AnchorQA]::GetClientRect($Handle,[ref]$r)) { throw "No client area" }
    $bitmap = New-Object Drawing.Bitmap $r.Width,$r.Height
    try {
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        $dc = $graphics.GetHdc()
        try {
            if (![AnchorQA]::PrintWindow($Handle,$dc,3)) { throw 'PrintWindow failed' }
        } finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
        $bitmap.Save((Join-Path $work "$Name.png"),[Drawing.Imaging.ImageFormat]::Png)
        return [AnchorQA]::Prompt($bitmap)
    } finally { $bitmap.Dispose() }
}
function Wait-Frame([IntPtr]$hwnd) {
    for ($idx=0; $idx -lt 60; $idx++) {
        $null=[AnchorQA]::PostMessage($hwnd,15,[IntPtr]::Zero,[IntPtr]::Zero)
        Start-Sleep -Milliseconds 90
        if (!(Test-Path "$work\replay")) {return}
    }
    throw "No replay frame"
}
function Invoke-ClientClick([IntPtr]$Handle, [int]$X, [int]$Y) {
    # Target only the process we created. Never touch the cursor or the keyboard.
    if ($Replay) {
        if (!$script:factor) { throw 'Capture a replay frame before clicking' }
        $px=[int]($X/$script:factor)
        $py=[int]($Y/$script:factor)
        foreach ($phase in 'move','down','up') {
           $cmd="$px $py"
           if ($phase -ne 'move') {$cmd+=" $phase"}
           [IO.File]::WriteAllText("$work\next",$cmd)
           Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
           Wait-Frame $Handle; Start-Sleep -Milliseconds 220
        }
        return
    }
    $xy = [IntPtr](($Y -shl 16) -bor $X)
    $null=[AnchorQA]::PostMessage($Handle,7,[IntPtr]::Zero,[IntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    foreach ($msg in 512,512,513,514) {
        if (![AnchorQA]::PostMessage($Handle,$msg,[IntPtr][int]($msg -eq 513),$xy)) { throw "PostMessage failed" }
        Start-Sleep -Milliseconds 190
    }
    Start-Sleep -Milliseconds 700
}
function Invoke-SmokePass([int]$Pass) {
    $pi = New-Object Diagnostics.ProcessStartInfo
    $pi.UseShellExecute = $false
    $pi.FileName = $Binary
    $pi.WorkingDirectory = $work
    $pi.EnvironmentVariables["ANCHOR_DATA_DIR"] = $work
    if ($Replay){$pi.EnvironmentVariables['ANCHOR_QA']='1'}
    $p = [Diagnostics.Process]::Start($pi)
    try {
        for ($i = 0; $i -lt 150; $i++) {
            if ($p.HasExited) { throw "Early exit $($p.ExitCode)" }
            $p.Refresh()
            if ($p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -like 'Anchor *') { break }
            Start-Sleep -Milliseconds 100
        }
        $h = $p.MainWindowHandle
        if ($h -eq [IntPtr]::Zero) { throw 'Window did not appear' }
        Start-Sleep -Milliseconds 1500
        if ($Replay) {
            $button = Save-ClientImage $h "home-$Pass"
            if ((!$LongAdvice -or $Pass -eq 1) -and $button.Width -le 45){throw 'Home did not render the add button'}
        } elseif ($Pass -eq 1) {
            # Keyboard navigation in the isolated release window only.
            foreach ($vk in 9,9,9,9,9,9,9,13) {
                $scan=if($vk -eq 9){0x000f0001}else{0x001c0001}
                $null=[AnchorQA]::PostMessage($h,256,[IntPtr]$vk,[IntPtr]$scan)
                Start-Sleep -Milliseconds 120
                $null=[AnchorQA]::PostMessage($h,257,[IntPtr]$vk,[IntPtr]($scan -bor 0xc0000000))
                Start-Sleep -Milliseconds 130
            }
            Start-Sleep -Milliseconds 450
        }
        if ($Replay -and $Pass -eq 1) {
            foreach ($name in 'empty','demo'){
                [IO.File]::WriteAllText("$work\next",$name)
                Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                Wait-Frame $h; Start-Sleep -Milliseconds 650
                $button=Save-ClientImage $h $name
            }
        }
        if ($LongAdvice -and $Replay -and $Pass -eq 1) {
            [IO.File]::WriteAllText("$work\next",'long-advice')
            Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
            Wait-Frame $h
            foreach ($size in 'compact','wide') {
                [IO.File]::WriteAllText("$work\next","$size-size")
                Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                Wait-Frame $h; Start-Sleep -Milliseconds 650
                [IO.File]::WriteAllText("$work\next",'600 300')
                Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                Wait-Frame $h
                [IO.File]::WriteAllText("$work\next",'wheel 5000')
                Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                Wait-Frame $h; Start-Sleep -Milliseconds 800
                $null=Save-ClientImage $h "long-$size-top"
                [IO.File]::WriteAllText("$work\next",'600 300')
                Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                Wait-Frame $h
                [IO.File]::WriteAllText("$work\next",'wheel -5000')
                Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                Wait-Frame $h; Start-Sleep -Milliseconds 1200
                $add=Save-ClientImage $h "long-$size-bottom"
                if ($add.Width -le 45) { throw "Long advice hid the add action at $size size" }
            }
            Invoke-ClientClick $h ($add.Left + [int]($add.Width/2)) ($add.Top + [int]($add.Height/2))
            $null=Save-ClientImage $h 'long-add'
        }
        if ($ExerciseFocus -and $Pass -eq 1 -and $Replay) {
            # The task list is prioritised; expand optional AI handoffs before testing them.
            Invoke-ClientClick $h 145 220
            $null=Save-ClientImage $h 'expanded'
            # Three proposed handoffs sit above the work list. Inspect inline details and collapse.
            Invoke-ClientClick $h 465 263
            $null=Save-ClientImage $h 'offer'
            Invoke-ClientClick $h 465 263
            Invoke-ClientClick $h 1015 263
            $null=Save-ClientImage $h 'pending'
            $data=Get-Content -LiteralPath "$work\board.json" -Raw -Encoding UTF8 | ConvertFrom-Json
            $run=$data.tasks[0].execution.run_id
            if (!$run -or !$data.tasks[0].execution.pending_prompt) { throw "Missing pending handoff" }
            Invoke-ClientClick $h 1015 263
            $data=Get-Content -LiteralPath "$work\board.json" -Raw -Encoding UTF8 | ConvertFrom-Json
            if ($data.tasks[0].execution.run_id -ne $run -or $data.tasks[3].execution.run_id) { throw "Retry replaced the run or copied the next row" }
            Invoke-ClientClick $h 280 538
            $null=Save-ClientImage $h 'sidebar'
            Invoke-ClientClick $h 850 610
            $null=Save-ClientImage $h 'checked'
            Invoke-ClientClick $h 1000 480
            $null=Save-ClientImage $h 'work'
            foreach ($layout in 'work','home','settings') {
                if ($layout -ne 'work') {
                    [IO.File]::WriteAllText("$work\next",$layout)
                    Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                    Wait-Frame $h
                }
                foreach ($size in 'compact','wide','default') {
                    [IO.File]::WriteAllText("$work\next","$size-size")
                    Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                    Wait-Frame $h; Start-Sleep -Milliseconds 650
                    $null=Save-ClientImage $h "$layout-$size"
                }
            }
            foreach ($name in 'delete','home','discuss','preferences','settings','providers','data','remote','activity','skill','herdr','end','report','summary','new','edit','plan','inbox','prompt','finish','study','ask','clear','import','capture','failure') {
                [IO.File]::WriteAllText("$work\next",$name)
                Move-Item -LiteralPath "$work\next" -Destination "$work\replay"
                Wait-Frame $h; Start-Sleep -Milliseconds 450
                $null = Save-ClientImage $h $name
            }
            # The QA sample is an unsaved draft. Close through the real confirmation UI.
            $null=$p.CloseMainWindow()
            Start-Sleep -Milliseconds 700
            $null = Save-ClientImage $h 'discard-confirmation'
            $modal=[Drawing.Bitmap]::FromFile("$work\discard-confirmation.png")
            try { $discard=[AnchorQA]::Discard($modal) } finally { $modal.Dispose() }
            if ($discard.Width -lt 30 -or $discard.Height -lt 15) { throw 'Missing draft discard confirmation' }
            Invoke-ClientClick $h ($discard.Left + [int]($discard.Width/2)) ($discard.Top + [int]($discard.Height/2))
            if (!$p.WaitForExit(5000)) { throw 'Draft discard did not close the window' }
        }
    } finally {
        if (!$p.HasExited) {
            $p.Refresh(); $null = $p.CloseMainWindow()
            if (!$p.WaitForExit(5000)) { $p.Kill(); $p.WaitForExit(); Write-Warning 'QA window was force-closed during cleanup.' }
        }
    }
    if ($p.ExitCode -ne 0) { throw "Unexpected exit $($p.ExitCode)" }
    $board = Get-Content -LiteralPath "$work\board.json" -Encoding UTF8 -Raw | ConvertFrom-Json
    if (!$Replay -and !(Get-Content -LiteralPath "$work\settings.json" -Raw -Encoding UTF8 | ConvertFrom-Json).guide_done){throw 'Skip did not persist'}
    if (!$Replay -and ($board.tasks.Count -or $board.current -or $board.events.Count -or $board.projects.Count -or $board.memory)) { throw 'Not a blank workspace' }
    if ($Replay -and (!$board.tasks.Count -or !$board.current)) { throw 'Seed board not persisted' }
    if ($ExerciseFocus -and !$board.tasks[0].steps[1].done) { throw 'Step check was not persisted' }
    return $board
}
$previous = [AnchorQA]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
    $first = Invoke-SmokePass 1
    $second = Invoke-SmokePass 2
    if (($first.tasks | ConvertTo-Json -Depth 12) -ne ($second.tasks | ConvertTo-Json -Depth 12)) {
        throw 'Tasks changed on restart'
    }
    Write-Output "OK: rendered twice, $($second.tasks.Count) tasks preserved"
} finally { $null = [AnchorQA]::SetThreadDpiAwarenessContext($previous) }
