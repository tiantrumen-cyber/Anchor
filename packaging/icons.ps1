$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$assets = Join-Path $PSScriptRoot '..\assets'
$bitmap = New-Object Drawing.Bitmap 1024,1024
$g = [Drawing.Graphics]::FromImage($bitmap)
$g.SmoothingMode = 'AntiAlias'
$g.ScaleTransform(4,4)
$shape = New-Object Drawing.Drawing2D.GraphicsPath
$shape.AddArc(4,4,132,132,180,90)
$shape.AddArc(120,4,132,132,270,90)
$shape.AddArc(120,120,132,132,0,90)
$shape.AddArc(4,120,132,132,90,90)
$shape.CloseFigure()
$brush = New-Object Drawing.Drawing2D.LinearGradientBrush ([Drawing.Point]::new(40,0)),([Drawing.Point]::new(185,256)),([Drawing.Color]::FromArgb(85,113,101)),([Drawing.Color]::FromArgb(49,72,64))
$g.FillPath($brush,$shape)
$pen = New-Object Drawing.Pen ([Drawing.Color]::White),17
$pen.StartCap = $pen.EndCap = 'Round'
$g.DrawEllipse($pen,105,45,46,46)
$g.DrawLine($pen,128,91,128,206)
$g.DrawLine($pen,87,117,169,117)
$g.DrawBezier($pen,54,143,57,178,88,199,128,206)
$g.DrawBezier($pen,202,143,199,178,168,199,128,206)
$g.Dispose()
$brush.Dispose()
$shape.Dispose()
$pen.Dispose()
$sizes = @(16,20,24,32,40,48,64,128,256)
$ico = [IO.BinaryWriter]::new([IO.File]::Create("$assets\icon.ico"))
$ico.Write([uint16]0)
$ico.Write([uint16]1)
$ico.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
$data = [IO.MemoryStream]::new()
foreach($size in $sizes) {
    $scaled = New-Object Drawing.Bitmap $size,$size
    $g = [Drawing.Graphics]::FromImage($scaled)
    $g.InterpolationMode = 'HighQualityBicubic'
    $g.PixelOffsetMode = 'HighQuality'
    $g.DrawImage($bitmap,0,0,$size,$size)
    $g.Dispose()
    $png = [IO.MemoryStream]::new()
    $scaled.Save($png,[Drawing.Imaging.ImageFormat]::Png)
    if($size -eq 256) { [IO.File]::WriteAllBytes("$assets\icon.png",$png.ToArray()) }
    $ico.Write([byte]($size%256))
    $ico.Write([byte]($size%256))
    $ico.Write([uint16]0)
    $ico.Write([uint16]1)
    $ico.Write([uint16]32)
    $ico.Write([uint32]$png.Length)
    $ico.Write([uint32]($offset+$data.Length))
    $png.WriteTo($data)
    $png.Dispose()
    $scaled.Dispose()
}
$ico.Write($data.ToArray())
$ico.Dispose()
$data.Dispose()
$bitmap.Dispose()
