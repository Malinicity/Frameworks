# Drives the editor through UI Automation only. usage: ui.ps1 "dump" "press:File" "wait:600" "has:Save All" ...
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Steps)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$exe = 'C:\Users\Edward\Documents\Projectos\Frameworks\target\debug\editor.exe'
$p = Get-Process editor -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Select-Object -First 1
if (-not $p) { "editor is not running"; exit 1 }
$w = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
function All { $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) }
function Named($name) {
    $hits = @(All | Where-Object { $_.Current.Name -like $name })
    $control = $hits | Where-Object { $_.Current.ControlType.ProgrammaticName -ne "ControlType.Text" } | Select-Object -First 1
    if ($control) { $control } else { $hits | Select-Object -First 1 }
}
foreach ($step in $Steps) {
    $verb, $arg = $step -split ':', 2
    switch ($verb) {
        'dump' {
            $all = All
            "-- $($all.Count) elements"
            foreach ($e in $all) {
                $state = if (-not $e.Current.IsEnabled) { ' [disabled]' } else { '' }
                "  {0,-10} {1}{2}" -f $e.Current.ControlType.ProgrammaticName.Replace('ControlType.',''), $e.Current.Name, $state
            }
        }
        'like' { if (All | Where-Object { $_.Current.Name -like $arg } | Select-Object -First 1) { "PASS has '$arg'" } else { "FAIL missing '$arg'" } }
        'wait' { Start-Sleep -Milliseconds ([int]$arg) }
        'has' { if (Named $arg) { "PASS has '$arg'" } else { "FAIL missing '$arg'" } }
        'lacks' { if (Named $arg) { "FAIL still has '$arg'" } else { "PASS lacks '$arg'" } }
        'press' {
            $e = Named $arg
            if (-not $e) { "FAIL cannot press '$arg': not found"; continue }
            $pat = $null
            if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pat)) { $pat.Invoke(); "pressed '$arg'" }
            elseif ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$pat)) { $pat.Toggle(); "toggled '$arg'" }
            else { "FAIL '$arg' has neither Invoke nor Toggle" }
            Start-Sleep -Milliseconds 700
        }
        'focus' {
            $e = Named $arg
            if (-not $e) { "FAIL cannot focus '$arg': not found"; continue }
            $e.SetFocus(); "focused '$arg'"
            Start-Sleep -Milliseconds 700
        }
        'focused' {
            $f = [System.Windows.Automation.AutomationElement]::FocusedElement
            "focus is on: {0} '{1}'" -f $f.Current.ControlType.ProgrammaticName, $f.Current.Name
        }
        'type' {
            Add-Type -AssemblyName System.Windows.Forms
            Add-Type -Namespace Probe -Name User -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();'
            if ([Probe.User]::GetForegroundWindow() -ne $p.MainWindowHandle) { "FAIL editor is not the foreground window, not typing"; continue }
            [System.Windows.Forms.SendKeys]::SendWait($arg)
            "typed '$arg'"
            Start-Sleep -Milliseconds 700
        }
        'value' {
            $e = Named $arg
            $pat = $null
            if ($e -and $e.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$pat)) { "value of '$arg' = '$($pat.Current.Value)'" } else { "FAIL no value for '$arg'" }
        }
    }
}
