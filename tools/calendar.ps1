# Independently generate Taiwan lunar dates with Windows .NET, using official Taiwan office holiday records.
[CmdletBinding()]
param([string]$Office2026=(Join-Path $PSScriptRoot '..\.build\office.json'),[string]$Office2027=(Join-Path $PSScriptRoot '..\.build\office2.json'),[string]$Output=(Join-Path $PSScriptRoot '..\src\calendar.csv'))
$ErrorActionPreference='Stop'
$office=@{}
foreach($path in @($Office2026,$Office2027)){
 foreach($record in (Get-Content -LiteralPath $path -Raw -Encoding UTF8|ConvertFrom-Json)){
   if($record.name -ne '軍人節'){$office[[string]$record.date]=$record}
 }
}
$short=@{'中華民國開國紀念日'='元旦';'民族掃墓節'='清明節';'和平紀念日'='二二八';'行憲紀念日'='行憲日';'臺灣光復暨金門古寧頭大捷紀念日'='光復節'}
$calendar=New-Object Globalization.TaiwanLunisolarCalendar
$months=@('','正月','二月','三月','四月','五月','六月','七月','八月','九月','十月','十一月','十二月')
$days=@('','初一','初二','初三','初四','初五','初六','初七','初八','初九','初十','十一','十二','十三','十四','十五','十六','十七','十八','十九','二十','廿一','廿二','廿三','廿四','廿五','廿六','廿七','廿八','廿九','三十')
$rows=[Collections.Generic.List[string]]::new()
for($d=[datetime]'2026-01-01';$d -le [datetime]'2028-01-02';$d=$d.AddDays(1)){
 $date=$d.ToString('yyyyMMdd',[Globalization.CultureInfo]::InvariantCulture)
 $m=$calendar.GetMonth($d)
 $leap=$calendar.GetLeapMonth($calendar.GetYear($d),$calendar.GetEra($d))
 if($leap -gt 0 -and $m -eq $leap){$month='閏'+$months[$m-1]}else{if($leap -gt 0 -and $m -gt $leap){$m--};$month=$months[$m]}
 $day=$days[$calendar.GetDayOfMonth($d)]
 $record=$office[$date];$off=0;$holiday=''
 if($d.Year -eq 2028){$off=1;if($d.Day -eq 1){$holiday='元旦'}}
 elseif($record){
  if($record.isholiday -eq '是'){$off=1}
  if($record.holidaycategory -eq '補假'){$holiday='補假'}
  elseif($record.name -and $short.ContainsKey([string]$record.name)){$holiday=$short[[string]$record.name]}
  elseif($record.name){$holiday=[string]$record.name}
  elseif($record.description -like '*小年夜*'){$holiday='小年夜'}
 }elseif($d.DayOfWeek -in @([DayOfWeek]::Saturday,[DayOfWeek]::Sunday)){throw "Missing official weekend record: $date"}
 if($holiday.Contains(',')){throw "Unexpected CSV delimiter in holiday name: $date"}
 $rows.Add("$date,$month,$day,$holiday,$off")
}
if($rows.Count -ne 732){throw 'Unexpected day count'}
[IO.File]::WriteAllText($Output,($rows -join "`n")+"`n",[Text.UTF8Encoding]::new($false))
