Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$exe = 'C:\Users\Edward\Documents\Projectos\Frameworks\target\debug\editor.exe'
$p = Get-Process editor | Where-Object { $_.Path -eq $exe } | Select-Object -First 1
"main window title: '$($p.MainWindowTitle)'  handle: $($p.MainWindowHandle)"
$mine = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id
$tops = [System.Windows.Automation.AutomationElement]::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $mine)
"top-level windows of the process: $($tops.Count)"
foreach ($w in $tops) {
    $inside = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    "window '{0}' class='{1}' framework={2} offscreen={3} rect={4} descendants={5}" -f $w.Current.Name, $w.Current.ClassName, $w.Current.FrameworkId, $w.Current.IsOffscreen, $w.Current.BoundingRectangle, $inside.Count
    foreach ($e in $inside) { "  {0} | {1}" -f $e.Current.ControlType.ProgrammaticName, $e.Current.Name }
}
