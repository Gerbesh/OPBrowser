import * as line from "./services.js";

const board = new line.Timetable();
const field = id => document.getElementById(id);

function paint() {
    const rows = board.services();
    rows.forEach(({ time, name, gate }, i) => {
        field("time" + i).textContent = time;
        field("place" + i).textContent = name;
        field("gate" + i).textContent = "Pier " + gate;
    });
    field("status").textContent = "Boarding now at pier " + rows[0].gate + " for " + rows[0].name;
}

import("./services.js").then(loaded => {
    if (loaded !== line) throw new Error("Duplicate timetable");
    paint();
    field("advance").addEventListener("click", () => {
        board.advance();
        paint();
    });
});
