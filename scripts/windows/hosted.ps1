# Shared preflight for the explicit, dedicated VM paths only.
function Assert-ClipHostedRunner([switch]$DisposableGitHubRunner) {
  if (!$DisposableGitHubRunner -or !$IsWindows -or ![Environment]::Is64BitProcess -or
      $env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
      $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
      $env:GITHUB_RUN_ID -notmatch '^[1-9][0-9]*$' -or
      ![IO.Directory]::Exists($env:RUNNER_TEMP) -or ![Environment]::UserInteractive -or
      [Diagnostics.Process]::GetCurrentProcess().SessionId -eq 0 -or
      $env:CLIPRIVA_ISOLATED_SMOKE -or $env:WEBVIEW2_USER_DATA_FOLDER -or
      $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -or $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER) {
    throw 'Requires an explicit, fresh, interactive GitHub-hosted Windows x64 VM'
  }
  $local = [Environment]::GetFolderPath('LocalApplicationData')
  if (![IO.Directory]::Exists($local)) { throw 'Missing VM profile root' }
  $path = Join-Path $local 'com.clipriva.desktop.windows-preview'
  if ((Test-Path -LiteralPath $path) -or (Get-Process -Name ClipRiva -ErrorAction SilentlyContinue)) {
    throw 'Refusing to reuse a profile or process'
  }
  return $path
}
