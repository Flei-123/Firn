'use strict'
// Prints the world settings of a level.dat, one fact per line. usage: world_facts.cjs <level.dat>
const fs = require('fs')
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const nbt = require(path.join(root, 'prismarine-nbt'))

// Vanilla stores optional fields Firn leaves at their defaults, so only what decides the world is compared.
const pick = (value, keys) => keys.map((k) => k + '=' + JSON.stringify(value?.[k])).join(' ')

nbt.parse(fs.readFileSync(process.argv[2])).then(({ parsed }) => {
  const data = nbt.simplify(parsed).Data
  const gen = data.WorldGenSettings
  console.log('level ' + pick(data, ['LevelName', 'GameType', 'Difficulty', 'DataVersion', 'version', 'hardcore']))
  console.log('worldgen ' + pick(gen, ['generate_features', 'bonus_chest']) + ' seed=' + nbt.simplify(parsed.value.Data).WorldGenSettings.seed)
  for (const name of Object.keys(gen.dimensions).sort()) {
    const g = gen.dimensions[name].generator
    const settings = typeof g.settings === 'string' ? g.settings : JSON.stringify((g.settings?.layers ?? []).map((l) => l.block + '*' + l.height)) + ' biome=' + g.settings?.biome
    console.log(`dimension ${name} type=${g.type} settings=${settings} preset=${g.biome_source?.preset} source=${g.biome_source?.type}`)
  }
})
