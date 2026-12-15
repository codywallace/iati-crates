// Read only pinned local IATI JSON definitions and XML fixtures. No API or database.
import {readFileSync as read} from 'node:fs';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
const [base, fixtures, validator] = process.argv.slice(2);
const {testRuleset} = await import(pathToFileURL(resolve(validator,'services/rulesValidator.js')));
const tables = name => JSON.parse(read('crates/iati-codelists/data/'+name+'.json','utf8')).entries.map(x=>x.code);
const ids = {'ORG-ID':new Set(), 'ORG-ID-PREFIX':new Set(tables('OrganisationRegistrationAgency'))};
const rules = new Map();
for (const [version,file] of JSON.parse(read(fixtures,'utf8'))){
    if(!rules.has(version)) rules.set(version, JSON.parse(read(join(base,'IATI-Rulesets-'+version,'rulesets/standard.json'),'utf8')));
    const xml = read(file,'utf8');
    const result = testRuleset(rules.get(version), xml, ids);
    const failed = result.filter(r=>r.result===false).map(r=>r.ruleCase.ruleInfo.id);
    console.log(JSON.stringify([...new Set(failed)].sort()));
}
