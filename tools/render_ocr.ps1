# Render each label in an isolated 40px cell using Windows text hinting.
param([Parameter(Mandatory=$true)][string]$Folder)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$labels = [IO.File]::ReadAllText((Join-Path $Folder 'labels.txt'))
$culture = [Globalization.CultureInfo]::GetCultureInfo('ja-JP')
$side = 40
$cols = 100
$width = $side * $cols
$height = $side * [Math]::Ceiling($labels.Length/$cols)
foreach ($size in 12,14,16,19) {
    foreach ($weight in [Windows.FontWeights]::Normal,[Windows.FontWeights]::Bold) {
        $face = [Windows.Media.Typeface]::new([Windows.Media.FontFamily]::new('Meiryo'),
            [Windows.FontStyles]::Normal,$weight,[Windows.FontStretches]::Normal)
        $visual = [Windows.Media.DrawingVisual]::new()
        $dc = $visual.RenderOpen()
        $dc.DrawRectangle([Windows.Media.Brushes]::White,$null,[Windows.Rect]::new(0,0,$width,$height))
        for ($i=0; $i -lt $labels.Length; $i++) {
            $t = [Windows.Media.FormattedText]::new([string]$labels[$i],$culture,
                [Windows.FlowDirection]::LeftToRight,$face,[double]$size,[Windows.Media.Brushes]::Black,1.0)
            $x = ($i % $cols)*$side + 8
            $y = [Math]::Floor($i/$cols)*$side + 3
            $dc.DrawText($t,[Windows.Point]::new($x,$y))
        }
        $dc.Close()
        $bitmap = [Windows.Media.Imaging.RenderTargetBitmap]::new($width,$height,96,96,[Windows.Media.PixelFormats]::Pbgra32)
        $bitmap.Render($visual)
        $png = [Windows.Media.Imaging.PngBitmapEncoder]::new()
        $png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
        $out = [IO.File]::Create((Join-Path $Folder "$size-$weight.png"))
        try { $png.Save($out) } finally { $out.Dispose() }
    }
}
