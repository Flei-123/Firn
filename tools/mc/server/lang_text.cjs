const fs = require('fs')

function chatFlattener(langPath) {
  const lang = langPath ? JSON.parse(fs.readFileSync(langPath, 'utf8')) : {}
  const format = (template, args) => {
    let next = 0
    return template.replace(/%(?:(\d+)\$)?s|%%/g, (m, idx) => (m === '%%' ? '%' : String(args[idx ? parseInt(idx, 10) - 1 : next++] ?? '')))
  }
  const render = (j) => {
    if (typeof j === 'string' || typeof j === 'number' || typeof j === 'boolean') return String(j)
    if (Array.isArray(j)) return j.map(render).join('')
    let out = j.text || ''
    if (j.translate) out += format(lang[j.translate] !== undefined ? lang[j.translate] : j.translate, (j.with || []).map(render))
    return out + (j.extra || []).map(render).join('')
  }
  // Only the packet's content is JSON text; a string argument such as "10.500000" is shown as it is.
  const flat = (content) => {
    try { return render(typeof content === 'string' ? JSON.parse(content) : content) } catch (e) { return String(content) }
  }
  return flat
}

module.exports = { chatFlattener }
