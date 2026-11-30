Option Explicit
If WScript.Arguments.Count <> 3 Then WScript.Quit 2
Dim shell, q, command
Set shell = CreateObject("WScript.Shell")
q = Chr(34)
command = q & WScript.Arguments(0) & q & " -NoLogo -NoProfile -NonInteractive -File " & _
          q & WScript.Arguments(1) & q & " -OpenCodeExe " & q & WScript.Arguments(2) & q & " -UpdateFeed"
WScript.Quit shell.Run(command, 0, True)
