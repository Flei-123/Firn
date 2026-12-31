'use strict'
// Clientbound play packet names of protocol 777 by id, for the raw-socket bots.
const protocol = JSON.parse(require('fs').readFileSync(require('path').join(__dirname, '../../mcgen/data_extra/pc/26.3/protocol.json'), 'utf8'))
const NAMES = {}
for (const [id, name] of Object.entries(protocol.play.toClient.types.packet[1][0].type[1].mappings)) NAMES[parseInt(id, 16)] = name.replace(/^packet_/, '')

module.exports = { NAMES }
