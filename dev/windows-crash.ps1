# Read native Streamerz crash details near the time in a crash report filename.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [datetime] $At,

    [ValidateRange(1, 60)]
    [int] $Minutes = 5
)

$filter = @{
    LogName = 'Application'
    ProviderName = 'Application Error'
    Id = 1000
    StartTime = $At.AddMinutes(-$Minutes)
    EndTime = $At.AddMinutes($Minutes)
}

try {
    $entries = @(Get-WinEvent -FilterHashtable $filter -ErrorAction Stop)
} catch {
    if ($_.FullyQualifiedErrorId -notlike 'NoMatchingEventsFound,*') {
        throw
    }
    $entries = @()
}

$crashes = @(foreach ($entry in $entries) {
    $data = @{}
    $xml = [xml] $entry.ToXml()
    foreach ($field in $xml.Event.EventData.Data) {
        if ($field -is [System.Xml.XmlElement] -and $field.HasAttribute('Name')) {
            $data[$field.GetAttribute('Name')] = $field.InnerText
        }
    }
    if ($data['AppName'] -ne 'Streamerz.exe') {
        continue
    }
    [pscustomobject] @{
        Time = $entry.TimeCreated.ToString('o')
        ProcessId = $data['ProcessId']
        AppVersion = $data['AppVersion']
        FaultingModule = $data['ModuleName']
        ModuleVersion = $data['ModuleVersion']
        ExceptionCode = $data['ExceptionCode']
        FaultingOffset = $data['FaultingOffset']
    }
})

ConvertTo-Json -InputObject $crashes
