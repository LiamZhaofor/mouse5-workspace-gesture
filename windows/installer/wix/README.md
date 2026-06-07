# Installer Plan

The first installer target is a WiX MSI that installs the per-user agent and optionally runs the driver installer elevated.

Developer commands:

```powershell
winget install --id WiXToolset.WiXToolset --exact
cd windows\installer\wix
wix build product.wxs -o ..\output\Mouse5WorkspaceGesture.msi
```

Driver install command used by the MSI custom action or by developers:

```powershell
pnputil /add-driver ..\..\driver\vhf-touchpad\mouse5-vhf-touchpad.inf /install
```

