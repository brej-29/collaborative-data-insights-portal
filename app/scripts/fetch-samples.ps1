# Downloads the open datasets used by tests/open_data.rs into app/samples (not committed).
# Sources and licences are listed in docs/PRODUCT_PLAN.md, section 10.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$out = Join-Path $PSScriptRoot "..\samples"
New-Item -ItemType Directory -Force $out | Out-Null
$kaggle = "https://www.kaggle.com/api/v1/datasets/download"
$zips = @{
  retail = "https://archive.ics.uci.edu/static/public/352/online+retail.zip"
  coffee = "$kaggle/ihelon/coffee-sales"
  gym    = "$kaggle/mexwell/gym-check-ins-and-user-metadata"
  cafe   = "$kaggle/ahmedmohamed2003/cafe-sales-dirty-data-for-cleaning-training"
}
foreach ($name in $zips.Keys) {
  $zip = Join-Path $out "$name.zip"
  Invoke-WebRequest $zips[$name] -OutFile $zip -UseBasicParsing
  Expand-Archive $zip (Join-Path $out $name) -Force
  Remove-Item $zip
}
New-Item -ItemType Directory -Force (Join-Path $out "hotel") | Out-Null
Invoke-WebRequest "https://raw.githubusercontent.com/rfordatascience/tidytuesday/master/data/2020/2020-02-11/hotels.csv" -OutFile (Join-Path $out "hotel\hotels.csv") -UseBasicParsing
Get-ChildItem $out -Recurse -File | Select-Object Length, FullName
