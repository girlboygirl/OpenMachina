# Maschine MK3 Windows baseline
# Run from an elevated PowerShell for the most complete driver information.

$ErrorActionPreference = 'Stop'

Write-Output 'Device nodes:'
Get-PnpDevice -PresentOnly |
    Where-Object { $_.InstanceId -like '*VID_17CC&PID_1600*' } |
    ForEach-Object {
        $driver = (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName 'DEVPKEY_Device_Driver' -ErrorAction SilentlyContinue).Data
        $service = (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName 'DEVPKEY_Device_Service' -ErrorAction SilentlyContinue).Data
        [pscustomobject]@{
            Status     = $_.Status
            Class      = $_.Class
            Name       = $_.FriendlyName
            Driver     = $driver
            Service    = $service
            InstanceId = $_.InstanceId
        }
    } |
    Format-Table -AutoSize -Wrap

Write-Output ''
Write-Output 'ASIO driver (64-bit):'
$asio = Get-ItemProperty 'HKLM:\SOFTWARE\ASIO\Maschine MK3' -ErrorAction SilentlyContinue
if ($null -eq $asio) {
    Write-Output '  not registered'
} else {
    Write-Output ("  Description: {0}" -f $asio.Description)
    Write-Output ("  CLSID:       {0}" -f $asio.CLSID)
    $server = Get-ItemProperty ("Registry::HKEY_CLASSES_ROOT\CLSID\{0}\InprocServer32" -f $asio.CLSID) -ErrorAction SilentlyContinue
    if ($null -ne $server) {
        Write-Output ("  DLL:         {0}" -f $server.'(default)')
        if (Test-Path $server.'(default)') {
            $version = (Get-Item $server.'(default)').VersionInfo
            Write-Output ("  FileVersion: {0}" -f $version.FileVersion)
        }
    }
}

Write-Output ''
Write-Output 'Audio endpoints:'
Get-PnpDevice -Class AudioEndpoint -PresentOnly -ErrorAction SilentlyContinue |
    Where-Object { $_.FriendlyName -match 'Maschine' } |
    Select-Object Status, FriendlyName, InstanceId |
    Format-Table -AutoSize -Wrap

Write-Output ''
Write-Output 'Driver store package:'
Get-ChildItem 'C:\Windows\System32\DriverStore\FileRepository' -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like 'nimc3usb*' } |
    Select-Object -ExpandProperty FullName
