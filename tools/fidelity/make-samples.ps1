# Makes the test PDFs that only Office and Edge can make, from made-up text.
# Usage: ./make-samples.ps1 -Out <folder>
param([Parameter(Mandatory)][string]$Out, [string[]]$Only = @('word', 'excel', 'powerpoint', 'edge'))

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path

$body = @(
    'Revenue grew by 12% in the second quarter, led by new orders in the north region. The team opened three branches, hired forty people and closed the year with a stronger cash position than planned.',
    'Delivery times improved from nine days to six. Most of the gain came from a simpler packing step and from moving the evening shift to the larger hall, which removed the queue at the loading gate.',
    'For the coming year the board expects moderate growth. Prices for paper and energy remain the main risk, and a second supplier has been approved to keep production running if deliveries are late.'
)

# Office refuses calls while it is still starting.
function Wait-Ready([scriptblock]$Call) {
    for ($i = 0; ; $i++) {
        try { return & $Call } catch { if ($i -ge 20) { throw }; Start-Sleep -Milliseconds 500 }
    }
}

function New-WordPdf([object]$Word, [string]$Name, [string]$Font, [int]$Align, [int]$Columns, [bool]$Tagged, [double]$Size = 11) {
    $doc = $Word.Documents.Add()
    try {
        $sel = $Word.Selection
        $sel.Font.Name = $Font
        $sel.Font.Size = 20; $sel.Font.Bold = 1
        $sel.TypeText('Quarterly report'); $sel.TypeParagraph()
        $sel.Font.Bold = 0; $sel.Font.Size = $Size
        if ($Columns -gt 1) {
            $sel.InsertBreak(3)
            $doc.Sections.Item(2).PageSetup.TextColumns.SetCount($Columns)
        }
        $sel.ParagraphFormat.Alignment = $Align
        foreach ($p in $body) { $sel.TypeText($p); $sel.TypeParagraph() }
        $sel.Font.Bold = 1; $sel.TypeText('Important: '); $sel.Font.Bold = 0
        $sel.TypeText('invoices sent after '); $sel.Font.Italic = 1; $sel.TypeText('30 June 2026'); $sel.Font.Italic = 0
        $sel.TypeText(' are paid in the next cycle, so send them early.'); $sel.TypeParagraph()
        $sel.ParagraphFormat.Alignment = 0
        $sel.Range.ListFormat.ApplyBulletDefault()
        foreach ($i in 'Confirm the final figures with the sales office before Friday', 'Send the signed contract to the supplier, with the new price list attached so that both sides work from the same numbers', 'Book the room') {
            $sel.TypeText($i); $sel.TypeParagraph()
        }
        $sel.Range.ListFormat.RemoveNumbers()
        $rows = @(@('Region', 'Orders', 'Value'), @('North', '1,284', '48,200'), @('South', '963', '31,750'), @('West', '1,107', '40,015'))
        $table = $doc.Tables.Add($sel.Range, 4, 3)
        $table.Borders.Enable = 1
        for ($r = 0; $r -lt 4; $r++) { for ($c = 0; $c -lt 3; $c++) { $table.Cell($r + 1, $c + 1).Range.Text = $rows[$r][$c] } }
        $doc.Sections.Item(1).Headers.Item(1).Range.Text = 'Northwind Paper - internal'
        $doc.Sections.Item(1).Headers.Item(1).Range.Font.Name = $Font
        $doc.ExportAsFixedFormat("$Out\$Name.pdf", 17, $false, 0, 0, 1, 1, 0, $true, $true, 1, $Tagged)
        "made $Name.pdf"
    } finally { $doc.Close(0) }
}

if ($Only -contains 'word') {
$word = New-Object -ComObject Word.Application
try {
    $word.Visible = $false; $word.DisplayAlerts = 0
    New-WordPdf $word 'word-calibri' 'Calibri' 0 1 $true
    New-WordPdf $word 'word-arial-justified' 'Arial' 3 1 $true 10
    New-WordPdf $word 'word-times-columns' 'Times New Roman' 3 2 $true
    New-WordPdf $word 'word-cambria-untagged' 'Cambria' 0 1 $false
    New-WordPdf $word 'word-georgia' 'Georgia' 0 1 $false 10.5
    New-WordPdf $word 'word-verdana' 'Verdana' 0 1 $true 9
    $doc = $word.Documents.Add()
    $sel = $word.Selection
    $sel.Font.Name = 'Nirmala UI'; $sel.Font.NameBi = 'Nirmala UI'; $sel.Font.Size = 12
    foreach ($p in 'यह किताब बहुत अच्छी है। हर विद्यार्थी को इसे पढ़ना चाहिए, क्योंकि इसमें सरल भाषा में ज्ञान की बातें लिखी हैं।', 'कृपया अपना नाम, पता और हस्ताक्षर नीचे लिखें। कार्यालय सोमवार से शुक्रवार तक खुला रहता है।') { $sel.TypeText($p); $sel.TypeParagraph() }
    $doc.ExportAsFixedFormat("$Out\word-hindi.pdf", 17, $false, 0, 0, 1, 1, 0, $true, $true, 1, $true)
    $doc.Close(0); 'made word-hindi.pdf'
} finally { $word.Quit(0); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($word) }
}

if ($Only -contains 'excel') {
$excel = New-Object -ComObject Excel.Application
try {
    Wait-Ready { $excel.Visible = $false; $excel.DisplayAlerts = $false }
    $book = Wait-Ready { $excel.Workbooks.Add() }; $sheet = $book.Worksheets.Item(1)
    $sheet.Cells.Font.Name = 'Arial'; $sheet.Cells.Font.Size = 10
    $data = @(@('Item', 'Quantity', 'Unit price', 'Total'), @('Paper A4, box', 120, 4.5, 540), @('Ink, black', 36, 18.25, 657), @('Binding wire', 14, 7.8, 109.2), @('Envelopes C5', 500, 0.06, 30))
    for ($r = 0; $r -lt $data.Count; $r++) { for ($c = 0; $c -lt 4; $c++) { $sheet.Range(('A', 'B', 'C', 'D')[$c] + ($r + 1)).Formula = ($data[$r][$c] -isnot [string]) ? $data[$r][$c].ToString([cultureinfo]::InvariantCulture) : [string]$data[$r][$c] } }
    $sheet.Range('A1:D1').Font.Bold = $true; $sheet.Range('C2:D5').NumberFormat = '#,##0.00'
    $sheet.Range('A1:D5').Borders.LineStyle = 1; [void]$sheet.Columns.AutoFit()
    $sheet.ExportAsFixedFormat(0, "$Out\excel-arial.pdf")
    $book.Close($false); 'made excel-arial.pdf'
} finally { Wait-Ready { $excel.Quit() }; [void][Runtime.InteropServices.Marshal]::ReleaseComObject($excel) }
}

# PowerPoint has one instance for everyone, so an open one is left alone.
if ($Only -notcontains 'powerpoint') {
} elseif (Get-Process POWERPNT -ErrorAction SilentlyContinue) {
    'PowerPoint is open: skipped its sample'
} else {
    $ppt = New-Object -ComObject PowerPoint.Application
    try {
        $deck = $ppt.Presentations.Add(0)
        $slide = $deck.Slides.Add(1, 2)
        $slide.Shapes.Item(1).TextFrame.TextRange.Text = 'Plan for the next quarter'
        $slide.Shapes.Item(2).TextFrame.TextRange.Text = "Open the new branch in May`rTrain the support team on the new system before the launch, with one short session every week`rReview prices"
        foreach ($i in 1, 2) { $slide.Shapes.Item($i).TextFrame.TextRange.Font.Name = 'Calibri' }
        $deck.SaveAs("$Out\powerpoint-calibri.pdf", 32)
        $deck.Close(); 'made powerpoint-calibri.pdf'
    } finally { $ppt.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($ppt) }
}

$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($edge -and $Only -contains 'edge') {
    $work = Join-Path ([IO.Path]::GetTempPath()) "pdfount-samples-$PID"
    New-Item -ItemType Directory -Force $work | Out-Null
    try {
        foreach ($f in @('browser-arial', 'Arial', 'left', 1), @('browser-georgia-justified', 'Georgia', 'justify', 1), @('browser-segoe-columns', 'Segoe UI', 'left', 2)) {
            $text = ($body | ForEach-Object { "<p>$_</p>" }) -join ''
            "<!doctype html><meta charset=utf-8><title>Report</title><style>body{font:13px '$($f[1])';margin:40px;line-height:1.5}div{text-align:$($f[2]);column-count:$($f[3]);column-gap:28px}td,th{border:1px solid #999;padding:5px 12px}</style><h1>Quarterly report</h1><div>$text</div><table><tr><th>Region<th>Orders<th>Value<tr><td>North<td>1,284<td>48,200<tr><td>South<td>963<td>31,750</table><p>Contact <a href='https://example.com'>our office</a> for the <b>full tables</b>.</p>" | Set-Content -Encoding utf8 "$work\$($f[0]).html"
            Start-Process -Wait -FilePath $edge -ArgumentList '--headless=new', '--disable-gpu', '--no-pdf-header-footer', "--user-data-dir=`"$work\profile`"", "--print-to-pdf=`"$Out\$($f[0]).pdf`"", "`"$work\$($f[0]).html`""
            "made $($f[0]).pdf"
        }
    } finally { Start-Sleep 1; Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue }
}
