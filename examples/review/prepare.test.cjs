"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const prepare = require("./prepare.cjs");
const withCheckout = require("./disposable.cjs");

test("reject an oversized Windows query before starting the CLI",
  {skip:process.platform !== "win32"}, () =>
    withCheckout(async ({cwd, env, sash}) => {
      const old = "私密".repeat(16384);
      await assert.rejects(prepare({cwd, env, sash},{old,new:"B",scope:"tracked",paths:[]}), e =>
        e.code === "SASH_WINDOWS_COMMAND_TOO_LONG" && !e.message.includes("私密"));
      assert.equal(fs.existsSync(env.SASH_STATE_DIR),false);
    }));

test("read a structured request before asking for edit choices", () =>
  withCheckout(async ({cwd, env, sash, run, python, writer}) => {
    const host = {cwd, env, sash};
    const folder = "fares [2026] & O'Brien";
    const local = folder + "/legacy";
    const a = local + "/票.ini", b = folder + "/新.ini";
    const read = file => fs.readFileSync(path.join(cwd, file));
    const write = (file, data) => fs.writeFileSync(path.join(cwd, file), data);
    fs.mkdirSync(path.join(cwd, local), {recursive:true});
    write(a, "staged content");
    run("git", ["-c","core.autocrlf=false","--literal-pathspecs","add","--",a]);
    const index = read(".git/index");
    const gbk = Buffer.from([0xc2, 0xa9]); // 漏 in GBK, © in UTF-8
    const before = Buffer.concat([gbk, Buffer.from("\r\n"), gbk]);
    write(a, before);
    write(b, "漏\n");
    write("ignored.ini", "漏");
    write(folder+"/notes.txt", "漏");
    const form = {old:"漏",new:"saved",scope:"working",paths:[folder],
      suffixes:[".ini"],encoding_paths:[local+"=gbk"]};
    const pending = prepare(host, form);
    form.paths[0] = "other";
    const review = await pending;
    const {id, files, counts, paths, encoding_paths} = JSON.parse(review.text);
    assert.deepEqual(paths, [folder]);
    assert.deepEqual(encoding_paths, [local+"=gbk"]);
    assert.deepEqual(counts, [3,0]);
    assert.deepEqual(files.map(f => [f.path, f.encoding, f.hits]), [
      [a,"gbk",[[1,1,"漏"],[2,1,"漏"]]], [b,"utf-8",[[1,1,"漏"]]],
    ]);
    assert.throws(() => review.select({id:"different", expect:3, write:[1,2]}), /selection/);
    assert.throws(() => review.select({id, expect:3, write:[1]}), /every target/);
    assert.throws(() => review.select({id, expect:3, write:[1,2], keep:[[1,1]]}), /count/);
    const choice = {id, expect:2, write:[1,2], keep:[[1,1]]};
    const {args, check} = review.selectKept(choice);
    assert.deepEqual(args, [id,"--old","漏","--new","saved","--scope","working",
      "--expect","2","--keep-line",a+":1","--receipt","--write",a,b]);
    assert.throws(() => review.select(choice), /already selected/);
    assert.deepEqual(read(a), before);
    assert.deepEqual(read(b), Buffer.from("漏\n"));
    assert.deepEqual(read(".git/index"), index);

    // Only the disposable fixture authorizes this exact command.
    const report = JSON.parse(run(python, ["-I","-S","-B",writer,"--sash",sash,...args]));
    assert.deepEqual(check(0, report).remaining, [{path:a,line:1,column:1}]);
    assert.throws(() => check(0, report), /already used/);
    assert.deepEqual(read(a), Buffer.concat([gbk, Buffer.from("\r\nsaved")]));
    assert.deepEqual(read(b), Buffer.from("saved\n"));
    assert.deepEqual(read("ignored.ini"), Buffer.from("漏"));
    assert.deepEqual(read(folder+"/notes.txt"), Buffer.from("漏"));
    assert.deepEqual(read(".git/index"), index);
    console.log("PASS prepared read, explicit choices, full receipt and unchanged staging");
  }));

test("preview literal lines across encodings, then require the original explicit selection", () =>
  withCheckout(async ({cwd, env, sash, run, python, writer}) => {
    const read = name => fs.readFileSync(path.join(cwd, name));
    const gbk = Buffer.from([0xc2, 0xa9]); // 漏
    const a = Buffer.concat([Buffer.from("# old "), gbk, Buffer.from(" "), gbk, Buffer.from("\r\n")]);
    const b = Buffer.from("\ufeff# oldish 漏\r\n # old 漏\r\n漏=漏\r\n", "utf16le");
    fs.writeFileSync(path.join(cwd, "a.ini"), a);
    fs.writeFileSync(path.join(cwd, "b.ini"), b);
    run("git", ["-c","core.autocrlf=false","add","--","a.ini","b.ini"]);
    const index = read(".git/index");
    const review = await prepare({cwd, env, sash}, {
      old:"漏", new:"saved", scope:"tracked", paths:[], suffixes:[".ini"], encoding_paths:["a.ini=gbk"],
    });
    const {id,counts} = JSON.parse(review.text);
    assert.deepEqual(counts, [6,0]);
    const rule = {keepPrefix:"# old"};
    const draft = review.preview(rule);
    assert.deepEqual(draft, {rule, expect:3, write:[2], keep:[[1,1],[2,1]]});
    assert.throws(() => review.selectKept({id,...draft}));
    assert.deepEqual(read("a.ini"), a);
    assert.deepEqual(read("b.ini"), b);
    assert.deepEqual(read(".git/index"), index);
    const {args,check} = review.selectKept({id,expect:3,write:[2],keep:[[1,1],[2,1]]});
    assert.deepEqual(args, [id,"--old","漏","--new","saved","--scope","tracked",
      "--expect","3","--keep-line","a.ini:1","--keep-line","b.ini:1","--receipt","--write","b.ini"]);
    const report = JSON.parse(run(python, ["-I","-S","-B",writer,"--sash",sash,...args]));
    assert.deepEqual(check(0, report).remaining, [
      {path:"a.ini",line:1,column:7}, {path:"a.ini",line:1,column:9}, {path:"b.ini",line:1,column:10},
    ]);
    assert.deepEqual(read("a.ini"), a);
    assert.deepEqual(read("b.ini"), Buffer.from("\ufeff# oldish 漏\r\n # old saved\r\nsaved=saved\r\n", "utf16le"));
    assert.deepEqual(read(".git/index"), index);
    console.log("PASS literal preview, separate selection and exact GBK and UTF-16LE receipt");
  }));

test("keep quotes, shell syntax, Unicode and trailing backslashes literal", () =>
  withCheckout(async ({cwd, env, sash, run}) => {
    const old = '{"key":"🚢"} & $env:PATH %PATH% \\';
    const next = 'send "a b" | $value \\';
    const name = "a [one] & two.txt";
    const file = path.join(cwd, name);
    fs.writeFileSync(file, "a\u202e" + old + "\r\n");
    run("git", ["-c","core.autocrlf=false","--literal-pathspecs","add","--",name]);
    const review = await prepare({cwd,env,sash}, {old,new:next,scope:"tracked",paths:[name]});
    assert(!review.text.includes("\u202e"));
    const view = JSON.parse(review.text);
    assert.equal(view.old, old);
    assert.equal(view.new, next);
    assert.deepEqual(view.files[0].hits, [[1,3,"a\u202e"+old]]);
    assert.equal(fs.readFileSync(file, "utf8"), "a\u202e" + old + "\r\n");
    console.log("PASS literal JSON, shell syntax, Unicode and trailing backslashes");
  }));

test("refuse a changed file even if every hit still has the same coordinates", () =>
  withCheckout(async ({cwd, env, sash, run, python, writer}) => {
    const name = "entry.txt", file = path.join(cwd, name);
    fs.writeFileSync(file, "a=OLD\n");
    run("git", ["-c","core.autocrlf=false","add","--",name]);
    const review = await prepare({cwd, env, sash}, {old:"OLD",new:"NEW",scope:"tracked",paths:[name]});
    const {id, files} = JSON.parse(review.text);
    assert.deepEqual(files[0].hits, [[1,3,"a=OLD"]]);
    assert.deepEqual(review.preview({all:true}), {rule:{all:true},expect:1,write:[1],keep:[]});
    fs.writeFileSync(file, "b=OLD\n");
    const args = review.select({id, expect:1, write:[1]});
    assert.deepEqual(args, [id,"--old","OLD","--new","NEW","--scope","tracked",
      "--expect","1","--receipt","--write",name]);
    const report = JSON.parse(run(python, ["-I","-S","-B",writer,"--sash",sash,...args], 1));
    assert.equal(report.phase, "plan");
    assert.equal(report.sash.reason, "changed_since_search");
    assert.deepEqual(report.written, []);
    assert.throws(() => review.receipt(report));
    assert.equal(fs.readFileSync(file, "utf8"), "b=OLD\n");
    console.log("PASS refusal after drift at unchanged hit coordinates");
  }));

test("reject missing scope, untrusted launches, cancelled and incomplete reads", () =>
  withCheckout(async ({cwd, env, sash}) => {
    const host = {cwd, env, sash};
    const form = {old:"OLD",new:"NEW",scope:"working",paths:[]};
    const file = path.join(cwd, "entry.txt");
    fs.writeFileSync(file, "OLD");
    await assert.rejects(prepare(host, {...form, paths:undefined}), /explicit paths/);
    for (const p of [".", "./", "../", "/a", "a//b", "C:/", "lib/*", "lib\\sub"]) {
      await assert.rejects(prepare(host, {...form, paths:["src", p]}), /explicit paths/);
    }
    await assert.rejects(prepare(host, {...form, scope:undefined}), /scope/);
    await assert.rejects(prepare(host, {...form, cwd}), /unexpected argument/);
    await assert.rejects(prepare(host, {...form, write:[1]}), /unexpected argument/);
    await assert.rejects(prepare({...host, sash:"sash"}, form), /absolute/);
    await assert.rejects(prepare({...host, env:{}}, form), /absolute/);
    await assert.rejects(prepare({...host, env:{...env,SASH_STATE_DIR:cwd}}, form), /private/);
    const alias = path.join(path.dirname(cwd), "alias");
    fs.symlinkSync(cwd, alias, process.platform === "win32" ? "junction" : "dir");
    const nested = path.join(alias, "missing", "state");
    await assert.rejects(prepare({...host, env:{...env,SASH_STATE_DIR:nested}}, form), /private/);
    assert.equal(fs.existsSync(path.join(cwd,"missing")), false);
    console.log("PASS reject aliased state before search");
    const local = path.join(cwd, path.basename(sash));
    fs.writeFileSync(local, "not an executable");
    await assert.rejects(prepare({...host, sash:local}, form), /outside/);
    fs.unlinkSync(local);
    await assert.rejects(prepare({...host, signal:AbortSignal.abort()}, form), /interrupted/);
    assert.equal(fs.existsSync(env.SASH_STATE_DIR), false);
    fs.writeFileSync(path.join(cwd, "gap.txt"), Buffer.from([0xff]));
    await assert.rejects(prepare(host, form), error => {
      const detail = JSON.parse(error.detail);
      assert.deepEqual(detail, {
        reason:"review_incomplete_search", issue_count:1, issues_truncated:false,
        issues:[{path:"gap.txt",reason:"invalid UTF-8; specify the file encoding",
          code:"invalid_utf8",invalid_utf8_at:0}],
      });
      return true;
    });
    assert.equal(fs.readFileSync(file, "utf8"), "OLD");
    fs.writeFileSync(path.join(cwd, "gap.txt"), "other");
    await assert.rejects(prepare(host, {...form,old:"missing"}), error =>
      JSON.parse(error.detail).reason === "no_original_matches");
  }));
