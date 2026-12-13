param([Parameter(Mandatory=$true)][string]$Executable)
# Native Windows UI Automation, exclusively targeting a newly launched test process.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root=[Windows.Automation.AutomationElement]::RootElement
$scope=[Windows.Automation.TreeScope]::Descendants
$ts=[Windows.Automation.TreeScope]::Children
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('injekt-ui-'+[Guid]::NewGuid())
New-Item -ItemType Directory $fixture | Out-Null
$exe=(Resolve-Path $Executable).Path
$proc=Start-Process -FilePath $exe -WorkingDirectory $fixture -PassThru
function Wait-For($what,[scriptblock]$check){
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do{try{$result=& $check;if($null -ne $result -and $result -ne $false){return $result}}catch{};Start-Sleep -Milliseconds 200}while($timer.Elapsed.TotalSeconds -lt 15)
    throw "Timed out: $what"
}
function ByName($parent,[string]$name){
    $condition=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$name)
    $parent.FindFirst($scope,$condition)
}
function Invoke-Element($e){
    $pattern=$e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
    $pattern.Invoke()
}
function AppWindow(){
    $proc.Refresh()
    if($proc.MainWindowHandle -ne 0){[Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)}
}
function Dialog(){
    $cond=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty,$proc.Id)
    foreach($w in $root.FindAll($ts,$cond)){if($w.Current.ClassName -eq '#32770'){return $w}}
    $app=AppWindow
    if($app){
        $cond=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ClassNameProperty,'#32770')
        return $app.FindFirst($scope,$cond)
    }
}
function ById($parent,[string]$id){
    $condition=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
    $parent.FindFirst($scope,$condition)
}
function Click-App([string]$name){
    $e=Wait-For "application control $name" { $app=AppWindow;if($app){ByName $app $name} }
    Invoke-Element $e
}
try{
    $null=Wait-For 'test window' {AppWindow}
    Click-App 'Open an existing .dat or .inj3 file'
    $d=Wait-For 'native open dialog' {Dialog}
    Invoke-Element (Wait-For 'Cancel button' {ById $d '2'})
    $null=Wait-For 'cancel returns to welcome' {if(!(Dialog)){ByName (AppWindow) 'Open an existing .dat or .inj3 file'}}
    Write-Output 'PASS native Open cancellation'
    Click-App '+ Typed'
    $d=Wait-For 'native Save dialog' {Dialog}
    Invoke-Element (Wait-For 'Cancel button' {ById $d '2'})
    $null=Wait-For 'save cancellation' {if(!(Dialog)){$true}}
    if(Get-ChildItem $fixture -File){throw 'Cancel created a file'}
    Write-Output 'PASS native Save cancellation'
    Click-App '+ Typed'
    $d=Wait-For 'native Save dialog' {Dialog}
    $file=Join-Path $fixture 'fixture.inj3'
    $edit=Wait-For 'file name field' {ById $d '1001'}
    $edit.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($file)
    Invoke-Element (Wait-For 'Save button' {ById $d '1'})
    $null=Wait-For 'typed file created' {Test-Path $file}
    $bytes=[IO.File]::ReadAllBytes($file)
    if([Text.Encoding]::ASCII.GetString($bytes,4,4) -ne 'INJ3'){throw 'Incorrect file header'}
    Write-Output 'PASS native typed file creation'
    Click-App 'Close'
    Click-App 'Open an existing .dat or .inj3 file'
    $d=Wait-For 'native Open dialog' {Dialog}
    $edit=Wait-For 'file name field' {ById $d '1001'}
    $edit.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($file)
    Invoke-Element (Wait-For 'Open button' {ById $d '1'})
    $null=Wait-For 'Data tab after open' {ByName (AppWindow) 'Data'}
    Write-Output 'PASS native typed file open'
}finally{
    # Never close any other Injekt Admin process.
    if(!$proc.HasExited){$proc.CloseMainWindow()|Out-Null;if(!$proc.WaitForExit(3000)){$proc.Kill();$proc.WaitForExit()}}
    Remove-Item $fixture -Recurse -Force -ErrorAction SilentlyContinue
}
