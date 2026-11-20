# Prints the page pictures of a job sheet or label (page-001.png,
# page-002.png... in -Folder) at their real size, with the printing of
# Windows (.NET System.Drawing). Uji-Bridge writes this file and runs it
# without a window (sheet_view.rs); no other program opens.
#
#   -Printer   the name of the printer
#   -Width     the paper width, 1/100 in (Letter 850, a 4 x 6 label 400)
#   -Height    the paper height, 1/100 in
#   -Copies    copies of each page
#   -Crisp     1: no smoothing (thermal labels; each picture pixel is a dot)
#   -ToFile    print into this file (only for a test with a PDF printer)

param(
    [Parameter(Mandatory = $true)][string]$Printer,
    [Parameter(Mandatory = $true)][string]$Folder,
    [Parameter(Mandatory = $true)][int]$Width,
    [Parameter(Mandatory = $true)][int]$Height,
    [int]$Copies = 1,
    [int]$Crisp = 0,
    [string]$Name = "Uji-Bridge",
    [string]$ToFile = ""
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$script:pages = @(Get-ChildItem -LiteralPath $Folder -Filter "page-*.png" | Sort-Object Name | ForEach-Object { $_.FullName })
if ($script:pages.Count -eq 0) { throw "No pages to print." }

$doc = New-Object System.Drawing.Printing.PrintDocument
$doc.DocumentName = $Name
$doc.PrinterSettings.PrinterName = $Printer
if (-not $doc.PrinterSettings.IsValid) { throw "The printer '$Printer' is not on this computer." }
$doc.PrinterSettings.Copies = [int16][Math]::Max(1, $Copies)
$doc.PrinterSettings.Collate = $true
if ($ToFile) {
    $doc.PrinterSettings.PrintToFile = $true
    $doc.PrinterSettings.PrintFileName = $ToFile
}

# The paper of the printer that has this size (within 0.05 in), else a
# paper of this size.
$paper = $null
foreach ($p in $doc.PrinterSettings.PaperSizes) {
    if ([Math]::Abs($p.Width - $Width) -le 5 -and [Math]::Abs($p.Height - $Height) -le 5) { $paper = $p; break }
}
if ($null -eq $paper) { $paper = New-Object System.Drawing.Printing.PaperSize("Uji-Bridge", $Width, $Height) }
$doc.DefaultPageSettings.PaperSize = $paper
$doc.DefaultPageSettings.Landscape = $false
$doc.DefaultPageSettings.Margins = New-Object System.Drawing.Printing.Margins(0, 0, 0, 0)
$doc.OriginAtMargins = $false
# No "Printing page 1 of 2" window.
$doc.PrintController = New-Object System.Drawing.Printing.StandardPrintController

$script:i = 0
$doc.add_PrintPage({
    param($sender, $e)
    $img = [System.Drawing.Image]::FromFile($script:pages[$script:i])
    try {
        $g = $e.Graphics
        $g.PageUnit = [System.Drawing.GraphicsUnit]::Display
        if ($Crisp -eq 1) {
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
            $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
        } else {
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        }
        # The drawing starts at the printable area: move back to the corner
        # of the paper, so the page has its real size and place.
        $x = - $e.PageSettings.HardMarginX
        $y = - $e.PageSettings.HardMarginY
        $g.DrawImage($img, [single]$x, [single]$y, [single]$Width, [single]$Height)
    } finally {
        $img.Dispose()
    }
    $script:i++
    $e.HasMorePages = $script:i -lt $script:pages.Count
})
$doc.Print()
