// Reads "id<TAB>version<TAB>range" lines on stdin; prints "id=true|false".
const semver = require('./semver');
const lines = require('fs').readFileSync(0, 'utf8').split('\n').filter(Boolean);
for (const l of lines) { const [id, v, r] = l.split('\t'); console.log(`${id}=${semver.satisfies(v, r)}`); }
