# Installer Notes

The WiX skeleton packages the agent and the experimental driver files. Driver
installation still needs an elevated custom action or an explicit post-install
step:

```powershell
pnputil /add-driver mouse5-vhf-touchpad.inf /install
```

For local experiments:

```powershell
bcdedit /set testsigning on
shutdown /r /t 0
```

Then install the test-signed package from an elevated terminal.
