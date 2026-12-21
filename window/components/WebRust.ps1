# Vista nativa de resultados de SUPER GRAFO. Solo lectura local.
$rustWebPage=New-WorkbenchPage 'Escuela web'; $tabs.TabPages.Add($rustWebPage)
$rustWebTitle=New-Object Windows.Forms.Label
$rustWebTitle.Text='Escuela web de Rust'
$rustWebTitle.Font=New-Object Drawing.Font('Segoe UI Semibold',24)
$rustWebTitle.SetBounds(24,22,830,45)
$rustWebInfo=New-Object Windows.Forms.Label
$rustWebInfo.Text='Busca en capturas locales de Rust y Cargo. Esta consulta no abre Internet ni llama a Qwen.'
$rustWebInfo.ForeColor=[Drawing.Color]::Silver
$rustWebInfo.SetBounds(25,76,835,38); $rustWebInfo.Anchor='Top,Left,Right'
$rustWebQuery=New-Object Windows.Forms.TextBox
$rustWebQuery.Font=New-Object Drawing.Font('Segoe UI',12)
$rustWebQuery.BackColor=[Drawing.ColorTranslator]::FromHtml('#20262E')
$rustWebQuery.ForeColor=$form.ForeColor
$rustWebQuery.SetBounds(24,126,635,30); $rustWebQuery.Anchor='Top,Left,Right'
$rustWebQuery.Text='¿Cómo compilo las pruebas sin ejecutarlas?'
$rustWebSearch=New-WorkbenchButton 'Buscar evidencia' 677 123 175
$rustWebSearch.Anchor='Top,Right'
$rustWebPositive=New-WorkbenchButton 'Ejemplo con evidencia' 24 175 222
$rustWebNegative=New-WorkbenchButton 'Ejemplo sin evidencia' 264 175 218
$rustWebState=New-Object Windows.Forms.Label
$rustWebState.Font=New-Object Drawing.Font('Segoe UI Semibold',16)
$rustWebState.SetBounds(24,237,830,40); $rustWebState.Anchor='Top,Left,Right'
$rustWebState.Text='Esperando una pregunta'
$rustWebResult=New-Object Windows.Forms.TextBox
$rustWebResult.Multiline=$true; $rustWebResult.ReadOnly=$true
$rustWebResult.ScrollBars='Vertical'; $rustWebResult.WordWrap=$true
$rustWebResult.SetBounds(24,292,830,415); $rustWebResult.Anchor='Top,Bottom,Left,Right'
$rustWebResult.Font=New-Object Drawing.Font('Segoe UI',11)
$rustWebResult.BackColor=[Drawing.ColorTranslator]::FromHtml('#20262E')
$rustWebResult.ForeColor=$form.ForeColor
$rustWebResult.Text='Cuando haya una cita, verás el texto, la URL y la revisión exacta de la captura.'
$rustWebPage.Controls.AddRange(@($rustWebTitle,$rustWebInfo,$rustWebQuery,$rustWebSearch,$rustWebPositive,$rustWebNegative,$rustWebState,$rustWebResult))
function Resize-RustWebPage {
    $w=$rustWebPage.ClientSize.Width
    $h=$rustWebPage.ClientSize.Height
    if($w -lt 360 -or $h -lt 342){return}
    $rustWebQuery.SetBounds(24,126,$w-240,30)
    $rustWebSearch.SetBounds($w-199,123,175,34)
    $rustWebResult.SetBounds(24,292,$w-48,$h-316)
    $rustWebInfo.Width=$w-48
    $rustWebState.Width=$w-48
}
foreach($control in @($rustWebQuery,$rustWebSearch,$rustWebResult,$rustWebInfo,$rustWebState)){
    $control.Anchor='Top,Left'
}
$rustWebPage.Add_Resize({Resize-RustWebPage})
$rustWebPage.Add_Enter({Resize-RustWebPage})

$rustWebSearch.Add_Click({
    if($script:wbProcess){return}
    $q=$rustWebQuery.Text.Trim()
    if(!$q){$rustWebState.Text='Escribe una pregunta'; return}
    $rustWebState.ForeColor=[Drawing.Color]::Silver
    $rustWebState.Text='Consultando la memoria de SUPER GRAFO…'
    $rustWebResult.Clear()
    Invoke-WorkbenchCommand @{action='consultar';modo='bilingue';pregunta=$q} {
        param($reply)
        $count=@($reply.citas).Count
        $nl=[Environment]::NewLine
        if($reply.estado -eq 'citas_encontradas' -and $count -gt 0){
            $rustWebState.ForeColor=[Drawing.ColorTranslator]::FromHtml('#80DDC7')
            $rustWebState.Text="Evidencia encontrada | $count cita(s)"
            $blocks=foreach($hit in $reply.citas){
                $label=("{0}  •  revisión {1}, bloque {2}" -f $hit.fuente,$hit.revision,$hit.bloque)
                $label+$nl+$nl+$hit.cita+$nl+$nl+$hit.url
            }
            $rustWebResult.Text=$blocks -join ($nl+$nl+'──────────'+$nl+$nl)
        } else {
            $rustWebState.ForeColor=[Drawing.ColorTranslator]::FromHtml('#FFD18C')
            $rustWebState.Text='Sin evidencia suficiente'
            $rustWebResult.Text='La documentación guardada no respalda una respuesta a esta pregunta.'+$nl+'No se generó una respuesta ni se usó Qwen.'
        }
    } 'web-rust'
})
$rustWebQuery.Add_KeyDown({param($sender,$e) if($e.KeyCode -eq 'Enter'){$e.SuppressKeyPress=$true;$rustWebSearch.PerformClick()}})
$rustWebPositive.Add_Click({ $rustWebQuery.Text='¿Cómo compilo las pruebas sin ejecutarlas?'; $rustWebSearch.PerformClick() })
$rustWebNegative.Add_Click({ $rustWebQuery.Text='¿Cuánta VRAM usa cargo test en mi RTX 3060?'; $rustWebSearch.PerformClick() })
